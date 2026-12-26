//! Publicação no GitHub: casos do pacote `publicacao`.
//!
//! O GitHub inteiro responde pelo portão. O servidor git fala por linhas fixas do protocolo
//! (`pkt-line`): um repositório vazio ou com uma `main`, e o envio aceito.

use std::fmt::Debug;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::time::timeout;
use warden_core::{CancellationToken, PackId};
use warden_packwiz::{CurseForgeFile, HashFormat, Metafile, Side};
use warden_project::transaction::PackTransaction;
use warden_versioning::publish::{Published, PublishedVersion};
use warden_versioning::{Identity, InitialPoint, Moment, PackRepo, SaveVersion};

use crate::commands::github::{GithubSetup, client, setup_impl, stored_link};
use crate::commands::inventory::pack_root;
use crate::commands::packs::trash_impl;
use crate::commands::publish::{
    PUBLISH_RUN, PublishPlan, PublishRunRequest, plan_impl, retry_release_impl, run_impl,
};
use crate::commands::versioning::set_final_impl;
use crate::error::AppError;
use crate::lock_rule_tests::gate::{Answer, NetGate, Request};
use crate::lock_rule_tests::support::{
    case_state, github_on_gate, pack_with_mods, packwiz, save_curseforge_key,
};
use crate::lock_rule_tests::templates::{Failure, no_network, to_the_end, uses_network};
use crate::state::AppState;
use crate::test_session::as_player::tests::{REPO, link_repository};

type Route = (&'static str, &'static str);
type Setup = (TempDir, NetGate, Arc<AppState>, PackId);

const MODRINTH_FILES: Route = ("POST", "/v2/version_files");
const CURSEFORGE_FILES: Route = ("POST", "/v1/mods/files");
const NAMES: Route = ("GET", "/v2/versions");
const USER: Route = ("GET", "/github/user");
const CREATE_REPO: Route = ("POST", "/github/user/repos");
const REFS: Route = ("GET", "/git/dono/vale.git/info/refs");
const PUSH: Route = ("POST", "/git/dono/vale.git/git-receive-pack");
const FIND_RELEASE: Route = ("GET", "/github/repos/dono/vale/releases/tags/v1.0.0");
const RELEASE: Route = ("POST", "/github/repos/dono/vale/releases");
/// Os pedidos de uma publicação, na ordem.
const PUBLICATION: [Route; 6] = [NAMES, USER, REFS, PUSH, FIND_RELEASE, RELEASE];

/// Um commit que este computador não conhece.
const FOREIGN: &str = "1111111111111111111111111111111111111111";
const CONFIG: &str = "config/vale-server.toml";

/// Só para o teste não ficar preso se o defeito voltar: o caso certo nunca espera este tempo.
const LIMIT: Duration = Duration::from_secs(60);
/// Para o que tem de terminar com a rede presa. Menor que o tempo-limite do HTTP (30 s).
const FREE_LIMIT: Duration = Duration::from_secs(10);

/// Uma linha do protocolo do git, com o tamanho na frente.
fn pkt(line: &str) -> String {
    format!("{:04x}{line}", line.len() + 4)
}

/// As referências do repositório, com a `main` em `main` (`None`: vazio).
fn refs(main: Option<&str>) -> Answer {
    let first = main.map_or_else(
        || format!("{} capabilities^{{}}\0report-status\n", "0".repeat(40)),
        |main| format!("{main} refs/heads/main\0report-status\n"),
    );
    let service = pkt("# service=git-receive-pack\n");
    Answer::bytes(format!("{service}0000{}0000", pkt(&first)))
}

fn response(route: Route) -> Answer {
    match route {
        USER => Answer::json(&json!({ "login": "dono" })),
        REFS => refs(None),
        PUSH => Answer::bytes(format!(
            "{}{}{}0000",
            pkt("unpack ok\n"),
            pkt("ok refs/heads/main\n"),
            pkt("ok refs/tags/v1.0.0\n")
        )),
        FIND_RELEASE => Answer::json(&json!({})).with_status(404),
        RELEASE => {
            let url = "https://github.com/dono/vale/releases/tag/v1.0.0";
            Answer::json(&json!({ "id": 7, "html_url": url })).with_status(201)
        }
        _ => Answer::json(&json!([])),
    }
}

fn answer(gate: &NetGate, routes: &[Route]) {
    for &(method, path) in routes {
        gate.answer(method, path, response((method, path)));
    }
}

/// Responde ao que a publicação pede antes de `held`, que fica presa.
fn answer_until(gate: &NetGate, held: Route) {
    let before = PUBLICATION.iter().position(|route| *route == held).unwrap();
    answer(gate, &PUBLICATION[..before]);
}

/// Quantos pedidos a rota recebeu.
fn count(gate: &NetGate, (method, path): Route) -> usize {
    let of_route = |request: &&Request| request.method == method && request.path == path;
    gate.requests().iter().filter(of_route).count()
}

async fn reached(gate: &NetGate, (method, path): Route) {
    timeout(LIMIT, gate.reached(method, path))
        .await
        .unwrap_or_else(|_| panic!("não chegou a {method} {path}; {}", gate.summary()));
}

fn root(state: &AppState, pack: PackId) -> PathBuf {
    pack_root(state, pack).unwrap()
}

fn code(error: &AppError) -> Value {
    serde_json::to_value(error).unwrap()["code"]["code"].clone()
}

/// Muda a config, com o arquivo `extra` se houver, e salva `version` como final.
async fn save_final(state: &AppState, pack: PackId, version: &str, extra: Option<(&str, String)>) {
    let root = root(state, pack);
    let mut transaction = PackTransaction::new(root.clone());
    let config = format!("versao = \"{version}\"\n");
    transaction.write(CONFIG, config.into()).unwrap();
    if let Some((path, text)) = extra {
        transaction.write(path, text.into()).unwrap();
    }
    transaction
        .commit(&packwiz(state), &CancellationToken::new())
        .await
        .unwrap();
    let save = SaveVersion {
        version,
        tag_message: "Versão de teste\n",
        identity: &Identity::for_pack("Autor", None),
        when: Moment::now_utc(),
        mark_final: true,
    };
    PackRepo::open(&root).unwrap().save_version(&save).unwrap();
}

/// Um pack ligado ao repositório, com um mod do Modrinth e a versão final 1.0.0.
async fn setup_with(extra: Option<(&str, String)>) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let gate = NetGate::start().await;
    let mut state = case_state(dir.path(), &gate);
    github_on_gate(&mut state, &gate);
    save_curseforge_key(&state);
    let pack = pack_with_mods(&state, dir.path(), 1);
    assert_eq!(REPO, "dono/vale", "as rotas deste arquivo");
    link_repository(&state, pack);
    let identity = Identity::for_pack("Autor", None);
    let created = InitialPoint::Created;
    PackRepo::init(&root(&state, pack), created, &identity, Moment::now_utc()).unwrap();
    save_final(&state, pack, "1.0.0", extra).await;
    (dir, gate, Arc::new(state), pack)
}

async fn setup() -> Setup {
    setup_with(None).await
}

async fn publish(state: Arc<AppState>, pack: PackId) -> Result<Published, AppError> {
    let request = PublishRunRequest {
        version: "1.0.0".into(),
        player_notes: String::new(),
        replace_remote: None,
        utc_offset_minutes: 0,
    };
    let operation = state.operations.start(PUBLISH_RUN, Some(pack), false);
    let result = Box::pin(run_impl(&state, &operation, pack, &request)).await;
    operation.finish(result)
}

async fn plan(
    state: Arc<AppState>,
    pack: PackId,
    version: &'static str,
) -> Result<PublishPlan, AppError> {
    let cli = packwiz(&state);
    Box::pin(plan_impl(&state, &cli, pack, version.into())).await
}

async fn retry(state: Arc<AppState>, pack: PackId) -> Result<Published, AppError> {
    retry_release_impl(&state, pack, "1.0.0").await
}

fn published(root: &std::path::Path) -> Vec<PublishedVersion> {
    PackRepo::open(root).unwrap().published_versions().unwrap()
}

/// Publica com a Release recusada: a 1.0.0 fica no ar, com a Release pendente.
async fn publish_without_release((_, gate, state, pack): &Setup) {
    answer_until(gate, RELEASE);
    let refused = Answer::json(&json!({ "message": "recusada" })).with_status(403);
    gate.answer(RELEASE.0, RELEASE.1, refused);
    let error = publish(Arc::clone(state), *pack).await.unwrap_err();
    assert_eq!(code(&error), "RELEASE_PENDING");
}

// Publicar.

async fn run_held(held: Route) -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup().await;
    answer_until(&gate, held);
    let command = publish(Arc::clone(&state), pack);
    uses_network(&state.locks, &gate, pack, held, command).await
}

pub(crate) async fn run_names() -> Result<(), Failure> {
    run_held(NAMES).await
}

pub(crate) async fn run_user() -> Result<(), Failure> {
    run_held(USER).await
}

pub(crate) async fn run_refs() -> Result<(), Failure> {
    run_held(REFS).await
}

pub(crate) async fn run_push() -> Result<(), Failure> {
    run_held(PUSH).await
}

pub(crate) async fn run_release() -> Result<(), Failure> {
    run_held(RELEASE).await
}

pub(crate) async fn run_to_the_end() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup().await;
    answer(&gate, &PUBLICATION);
    let command = publish(Arc::clone(&state), pack);
    let done = to_the_end(&gate, pack, command).await?.unwrap();
    assert_eq!((done.version.as_str(), done.release.id), ("1.0.0", 7));
    assert_eq!(done.pack_link, gate.url("/raw/dono/vale/main/pack.toml"));
    let published = published(&root(&state, pack));
    assert_eq!(published.len(), 1);
    assert!(!published[0].release_pending);
    Ok(())
}

// Tentar de novo.

pub(crate) async fn retry_release() -> Result<(), Failure> {
    let setup = setup().await;
    publish_without_release(&setup).await;
    let (_dir, gate, state, pack) = setup;
    gate.hold(RELEASE.0, RELEASE.1);
    let command = retry(Arc::clone(&state), pack);
    uses_network(&state.locks, &gate, pack, RELEASE, command).await
}

pub(crate) async fn retry_to_the_end() -> Result<(), Failure> {
    let setup = setup().await;
    publish_without_release(&setup).await;
    let (_dir, gate, state, pack) = setup;
    assert!(published(&root(&state, pack))[0].release_pending);
    answer(&gate, &[RELEASE]);
    let command = retry(Arc::clone(&state), pack);
    let done = to_the_end(&gate, pack, command).await?.unwrap();
    assert_eq!((done.version.as_str(), done.release.id), ("1.0.0", 7));
    assert!(!published(&root(&state, pack))[0].release_pending);
    Ok(())
}

// A prévia.

/// Com um mod da CurseForge na versão: cada loja é consultada numa fase.
async fn plan_store(answered: &[Route], held: Route) -> Result<(), Failure> {
    let file = CurseForgeFile {
        name: "Mod CF".into(),
        project_id: 400,
        file_id: 500,
        filename: "mod-cf.jar".into(),
        hash_format: HashFormat::Sha1,
        hash: "ab".repeat(20),
    };
    let metafile = Metafile::curseforge(&file, Side::Both).to_toml_string();
    let extra = Some(("mods/mod-cf.pw.toml", metafile));
    let (_dir, gate, state, pack) = setup_with(extra).await;
    for &(method, path) in answered {
        gate.answer(method, path, Answer::json(&json!({})));
    }
    let command = plan(Arc::clone(&state), pack, "1.0.0");
    uses_network(&state.locks, &gate, pack, held, command).await
}

pub(crate) async fn plan_modrinth() -> Result<(), Failure> {
    plan_store(&[], MODRINTH_FILES).await
}

pub(crate) async fn plan_curseforge() -> Result<(), Failure> {
    plan_store(&[MODRINTH_FILES], CURSEFORGE_FILES).await
}

async fn plan_held(answered: Route, held: Route) -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup().await;
    answer(&gate, &[answered]);
    let command = plan(Arc::clone(&state), pack, "1.0.0");
    uses_network(&state.locks, &gate, pack, held, command).await
}

pub(crate) async fn plan_refs() -> Result<(), Failure> {
    plan_held(NAMES, REFS).await
}

pub(crate) async fn plan_names() -> Result<(), Failure> {
    plan_held(REFS, NAMES).await
}

// O repositório do pack.

async fn create_repo(state: Arc<AppState>, pack: PackId) -> Result<(), AppError> {
    let setup = GithubSetup::Create {
        name: "novo".into(),
        private: false,
    };
    let client = client(&state).await?;
    setup_impl(&state, &client, pack, &setup).await.map(drop)
}

pub(crate) async fn setup_user() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup().await;
    let command = create_repo(Arc::clone(&state), pack);
    uses_network(&state.locks, &gate, pack, USER, command).await
}

/// Até o registro. A descrição é o nome lido antes da rede, e não o de um `pack.toml` que alguém
/// está gravando enquanto o GitHub responde.
pub(crate) async fn setup_to_the_end() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup().await;
    let manifest = root(&state, pack).join("pack.toml");
    gate.answer_with(USER.0, USER.1, move |_| {
        std::fs::write(&manifest, "gravação pela met").unwrap();
        response(USER)
    });
    let created = json!({
        "name": "novo", "owner": { "login": "dono" }, "private": false,
        "html_url": "https://github.com/dono/novo"
    });
    let created = Answer::json(&created).with_status(201);
    gate.answer(CREATE_REPO.0, CREATE_REPO.1, created);
    let command = create_repo(Arc::clone(&state), pack);
    to_the_end(&gate, pack, command).await?.unwrap();
    let link = stored_link(&state, pack).unwrap().unwrap();
    assert_eq!(link.repo().full_name(), "dono/novo");
    let request = gate.requests().pop().unwrap();
    let body: Value = serde_json::from_slice(&request.body).unwrap();
    assert_eq!(body["description"], "Vale");
    Ok(())
}

// Sem rede, mas com a trava de publicação.

pub(crate) async fn set_final() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup().await;
    let command = {
        let state = Arc::clone(&state);
        async move { set_final_impl(&state, pack, "1.0.0".into(), false).await }
    };
    no_network(&gate, pack, command).await?.unwrap();
    let versions = PackRepo::open(&root(&state, pack)).unwrap().versions();
    assert!(!versions.unwrap()[0].is_final);
    Ok(())
}

pub(crate) async fn trash() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup().await;
    let folder = root(&state, pack);
    let command = {
        let state = Arc::clone(&state);
        async move { trash_impl(&state, pack, "Vale").await }
    };
    no_network(&gate, pack, command).await?.unwrap();
    assert!(!folder.exists());
    assert!(state.packs.get(pack).is_err());
    Ok(())
}

/// Com o envio da 1.0.0 preso, `command` tem de entrar na fila da publicação. Aí o GitHub
/// responde, a publicação termina e o resultado dele volta.
async fn after_the_publication<T: Debug + Send + 'static>(
    (_, gate, state, pack): &Setup,
    command: impl Future<Output = T> + Send + 'static,
) -> T {
    answer_until(gate, PUSH);
    let publishing = tokio::spawn(publish(Arc::clone(state), *pack));
    reached(gate, PUSH).await;
    // O envio já chegou; falta a resposta. O commit vem depois do valor antigo da `main`.
    let request = gate.requests().pop().unwrap();
    let commit = String::from_utf8(request.body[45..85].to_vec()).unwrap();
    gate.answer(REFS.0, REFS.1, refs(Some(&commit)));

    let mut waiting = tokio::spawn(command);
    tokio::select! {
        ended = &mut waiting => panic!("não esperou a publicação: {ended:?}"),
        queued = timeout(LIMIT, state.locks.publishing_awaited(*pack)) => {
            queued.expect("nem terminou nem entrou na fila da publicação");
        }
    }
    answer(gate, &PUBLICATION[3..]);
    publishing.await.unwrap().unwrap();
    timeout(LIMIT, waiting).await.unwrap().unwrap()
}

/// A trava de publicação, a versão final e a Lixeira não esperam a prévia que está em `held`.
async fn plan_leaves_the_publication_free(answered: Route, held: Route) {
    let (_dir, gate, state, pack) = setup().await;
    answer(&gate, &[answered]);
    let planning = tokio::spawn(plan(Arc::clone(&state), pack, "1.0.0"));
    reached(&gate, held).await;
    drop(
        timeout(FREE_LIMIT, state.locks.publishing(pack))
            .await
            .expect("a prévia segura a trava de publicação durante a rede"),
    );
    timeout(
        FREE_LIMIT,
        set_final_impl(&state, pack, "1.0.0".into(), true),
    )
    .await
    .expect("marcar a versão final esperou a prévia")
    .unwrap();
    // O nome errado basta: a recusa vem depois das travas.
    let refused = timeout(FREE_LIMIT, trash_impl(&state, pack, "Outro"))
        .await
        .expect("a Lixeira esperou a prévia")
        .unwrap_err();
    assert_eq!(code(&refused), "TRASH_CONFIRMATION");
    assert!(!planning.is_finished(), "a prévia não estava na rede");
    planning.abort();
}

mod tests {
    use super::*;

    #[tokio::test]
    async fn publicar_solta_o_pack_durante_os_nomes_das_notas() {
        super::run_names().await.unwrap();
    }

    #[tokio::test]
    async fn publicar_solta_o_pack_durante_a_conta() {
        super::run_user().await.unwrap();
    }

    #[tokio::test]
    async fn publicar_solta_o_pack_durante_as_referencias() {
        super::run_refs().await.unwrap();
    }

    #[tokio::test]
    async fn publicar_solta_o_pack_durante_o_envio() {
        super::run_push().await.unwrap();
    }

    #[tokio::test]
    async fn publicar_solta_o_pack_durante_a_release() {
        super::run_release().await.unwrap();
    }

    #[tokio::test]
    async fn publicar_registra_a_versao_e_a_release_sem_rede() {
        super::run_to_the_end().await.unwrap();
    }

    #[tokio::test]
    async fn tentar_de_novo_solta_o_pack_durante_a_release() {
        super::retry_release().await.unwrap();
    }

    #[tokio::test]
    async fn tentar_de_novo_registra_a_release_sem_rede() {
        super::retry_to_the_end().await.unwrap();
    }

    #[tokio::test]
    async fn previa_solta_o_pack_durante_o_modrinth() {
        super::plan_modrinth().await.unwrap();
    }

    #[tokio::test]
    async fn previa_solta_o_pack_durante_a_curseforge() {
        super::plan_curseforge().await.unwrap();
    }

    #[tokio::test]
    async fn previa_solta_o_pack_durante_as_referencias() {
        super::plan_refs().await.unwrap();
    }

    #[tokio::test]
    async fn previa_solta_o_pack_durante_os_nomes_das_notas() {
        super::plan_names().await.unwrap();
    }

    #[tokio::test]
    async fn criar_o_repositorio_solta_o_pack_durante_a_conta() {
        super::setup_user().await.unwrap();
    }

    #[tokio::test]
    async fn criar_o_repositorio_usa_o_nome_lido_antes_da_rede() {
        super::setup_to_the_end().await.unwrap();
    }

    #[tokio::test]
    async fn versao_final_nao_usa_a_rede() {
        super::set_final().await.unwrap();
    }

    #[tokio::test]
    async fn lixeira_nao_usa_a_rede() {
        super::trash().await.unwrap();
    }

    #[tokio::test]
    async fn segunda_publicacao_espera_a_primeira() {
        let setup = setup().await;
        let again = publish(Arc::clone(&setup.2), setup.3);
        let error = after_the_publication(&setup, again).await.unwrap_err();
        assert_eq!(code(&error), "ALREADY_PUBLISHED");
        assert_eq!(count(&setup.1, PUSH), 1);
    }

    #[tokio::test]
    async fn tentar_de_novo_espera_a_publicacao() {
        let setup = setup().await;
        let command = retry(Arc::clone(&setup.2), setup.3);
        after_the_publication(&setup, command).await.unwrap();
    }

    /// Desmarcada no meio do envio, a versão iria ao ar sem ser final.
    #[tokio::test]
    async fn versao_final_espera_a_publicacao() {
        let setup = setup().await;
        let (state, pack) = (Arc::clone(&setup.2), setup.3);
        let command = async move { set_final_impl(&state, pack, "1.0.0".into(), false).await };
        let error = after_the_publication(&setup, command).await.unwrap_err();
        assert_eq!(code(&error), "VERSION_PUBLISHED");
    }

    #[tokio::test]
    async fn lixeira_espera_a_publicacao() {
        let setup = setup().await;
        let (state, pack) = (Arc::clone(&setup.2), setup.3);
        let command = async move { trash_impl(&state, pack, "Outro").await };
        let error = after_the_publication(&setup, command).await.unwrap_err();
        assert_eq!(code(&error), "TRASH_CONFIRMATION");
    }

    /// Entre o envio e o registro, o GitHub já tem a versão e este computador ainda não sabe.
    #[tokio::test]
    async fn previa_durante_o_envio_nao_diz_que_o_github_mudou() {
        let setup = setup().await;
        save_final(&setup.2, setup.3, "1.1.0", None).await;
        let command = plan(Arc::clone(&setup.2), setup.3, "1.1.0");
        let plan = after_the_publication(&setup, command).await.unwrap();
        assert!(plan.remote.unwrap().in_sync);
        assert_eq!(plan.last_published.as_deref(), Some("1.0.0"));
    }

    /// Retirar o pack da lista não pede trava nenhuma: a versão que já está subindo fica
    /// registrada na pasta.
    #[tokio::test]
    async fn esquecer_o_pack_durante_o_envio_ainda_registra_a_publicacao() {
        let (_dir, gate, state, pack) = setup().await;
        let folder = root(&state, pack);
        answer_until(&gate, PUSH);
        let publishing = tokio::spawn(publish(Arc::clone(&state), pack));
        reached(&gate, PUSH).await;
        state.packs.forget(pack).unwrap();
        answer(&gate, &PUBLICATION[3..]);
        publishing.await.unwrap().unwrap();
        let published = published(&folder);
        assert_eq!(published.len(), 1);
        assert!(!published[0].release_pending);
    }

    #[tokio::test]
    async fn previa_nas_referencias_nao_prende_a_publicacao() {
        plan_leaves_the_publication_free(NAMES, REFS).await;
    }

    #[tokio::test]
    async fn previa_nos_nomes_nao_prende_a_publicacao() {
        plan_leaves_the_publication_free(REFS, NAMES).await;
    }

    /// Outra publicação pode chegar ao GitHub entre a leitura daqui e a consulta: a prévia só
    /// acredita na divergência que se repete.
    #[tokio::test]
    async fn previa_confere_a_divergencia_uma_segunda_vez() {
        let (_dir, gate, state, pack) = setup().await;
        answer(&gate, &[NAMES]);
        let asked = AtomicUsize::new(0);
        gate.answer_with(REFS.0, REFS.1, move |_| {
            let first = asked.fetch_add(1, Ordering::SeqCst) == 0;
            refs(first.then_some(FOREIGN))
        });
        let plan = plan(state, pack, "1.0.0").await.unwrap();
        assert!(plan.remote.unwrap().in_sync);
        assert_eq!(count(&gate, REFS), 2);
    }

    #[tokio::test]
    async fn previa_com_divergencia_real_consulta_duas_vezes_e_a_mostra() {
        let (_dir, gate, state, pack) = setup().await;
        answer(&gate, &[NAMES]);
        gate.answer(REFS.0, REFS.1, refs(Some(FOREIGN)));
        let remote = plan(state, pack, "1.0.0").await.unwrap().remote.unwrap();
        assert!(!remote.in_sync);
        assert_eq!(remote.remote_main.as_deref(), Some(FOREIGN));
        assert_eq!(count(&gate, REFS), 2);
    }

    /// Só a Release falhou: publicar avisa que ela ficou pendente e "Tentar de novo" diz o motivo
    /// do GitHub.
    #[tokio::test]
    async fn release_recusada_fica_pendente_e_tentar_de_novo_diz_o_motivo() {
        let setup = setup().await;
        publish_without_release(&setup).await;
        let (_dir, _gate, state, pack) = setup;
        let error = retry(Arc::clone(&state), pack).await.unwrap_err();
        assert_eq!(code(&error), "GITHUB_PERMISSION_MISSING");
        assert!(published(&root(&state, pack))[0].release_pending);
    }
}

/// Diagnóstico temporário: falha de propósito, com o relatório da Lixeira no Windows.
mod diagnostico {
    use std::fmt::Write as _;
    use std::fs::OpenOptions;
    use std::io;
    use std::path::Path;
    use std::time::Instant;

    use warden_project::hygiene::system_trash;

    use super::*;

    /// Tudo o que há na árvore, com a própria raiz.
    fn tree(root: &Path) -> Vec<PathBuf> {
        let mut found = vec![root.to_path_buf()];
        let mut next = 0;
        while next < found.len() {
            if found[next].is_dir() {
                let inside: Vec<PathBuf> = std::fs::read_dir(&found[next])
                    .unwrap()
                    .map(|entry| entry.unwrap().path())
                    .collect();
                found.extend(inside);
            }
            next += 1;
        }
        found
    }

    #[cfg(windows)]
    fn open_alone(path: &Path) -> io::Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_BACKUP_SEMANTICS: sem ela não se abre pasta.
        OpenOptions::new()
            .read(true)
            .share_mode(0)
            .custom_flags(0x0200_0000)
            .open(path)
            .map(drop)
    }

    #[cfg(not(windows))]
    fn open_alone(path: &Path) -> io::Result<()> {
        OpenOptions::new().read(true).open(path).map(drop)
    }

    #[cfg(windows)]
    fn attributes(path: &Path) -> String {
        use std::os::windows::fs::MetadataExt;
        let attributes = std::fs::symlink_metadata(path).unwrap().file_attributes();
        format!("{attributes:#x}")
    }

    #[cfg(not(windows))]
    fn attributes(path: &Path) -> String {
        format!("{:?}", std::fs::symlink_metadata(path).unwrap().file_type())
    }

    fn busy(report: &mut String, label: &str, root: &Path) {
        let all = tree(root);
        writeln!(report, "[{label}] em uso, de {} itens:", all.len()).unwrap();
        for path in &all {
            if let Err(error) = open_alone(path) {
                let code = error.raw_os_error();
                writeln!(report, "  {} -> {code:?} {error}", path.display()).unwrap();
            }
        }
    }

    fn rename(report: &mut String, label: &str, folder: &Path) {
        let aside = folder.with_file_name("pack-ao-lado");
        let there = std::fs::rename(folder, &aside);
        writeln!(report, "[{label}] rename: {there:?}").unwrap();
        if there.is_ok() {
            let back = std::fs::rename(&aside, folder);
            writeln!(report, "[{label}] rename de volta: {back:?}").unwrap();
        }
    }

    fn send(report: &mut String, label: &str, path: &Path) -> bool {
        let started = Instant::now();
        let result = system_trash(path);
        writeln!(
            report,
            "[{label}] Lixeira: {result:?} em {} ms; ainda existe: {}",
            started.elapsed().as_millis(),
            path.exists()
        )
        .unwrap();
        result.is_ok()
    }

    /// Cópia sem nada aberto, com `.git` ou sem, e com os atributos de só leitura ou sem.
    fn copy(from: &Path, to: &Path, git: bool, keep_read_only: bool) {
        for path in tree(from) {
            let relative = path.strip_prefix(from).unwrap();
            if !git && relative.starts_with(".git") {
                continue;
            }
            let target = to.join(relative);
            if path.is_dir() {
                std::fs::create_dir_all(&target).unwrap();
            } else if keep_read_only {
                std::fs::copy(&path, &target).unwrap();
            } else {
                std::fs::write(&target, std::fs::read(&path).unwrap()).unwrap();
            }
        }
    }

    fn simple(folder: &Path) {
        std::fs::create_dir_all(folder).unwrap();
        std::fs::write(folder.join("a.txt"), "a").unwrap();
    }

    fn contents(report: &mut String, folder: &Path) {
        let all = tree(folder);
        let longest = all.iter().max_by_key(|path| path.as_os_str().len());
        let longest = longest.unwrap();
        writeln!(
            report,
            "[conteúdo] {} itens; maior caminho ({}): {}",
            all.len(),
            longest.as_os_str().len(),
            longest.display()
        )
        .unwrap();
        for path in &all {
            let name = path.strip_prefix(folder).unwrap().display();
            writeln!(report, "  {} {name}", attributes(path)).unwrap();
        }
    }

    #[tokio::test]
    async fn diagnostico_da_lixeira() {
        let mut report = String::from("\n");
        let out = &mut report;

        // 1. A pasta original logo depois do preparo e o comando de verdade, até 5 s.
        let (dir, _gate, state, pack) = setup().await;
        let folder = root(&state, pack);
        writeln!(
            out,
            "temp {} pack {}",
            dir.path().display(),
            folder.display()
        )
        .unwrap();
        busy(out, "logo", &folder);
        rename(out, "logo", &folder);
        let started = Instant::now();
        for attempt in 1..=6 {
            let result = trash_impl(&state, pack, "Vale").await;
            let elapsed = started.elapsed().as_millis();
            writeln!(out, "[comando {attempt}] {result:?} aos {elapsed} ms").unwrap();
            if result.is_ok() {
                break;
            }
            if attempt == 1 {
                writeln!(out, "  sobrou: {} itens", tree(&folder).len()).unwrap();
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        if folder.exists() {
            busy(out, "depois", &folder);
            rename(out, "depois", &folder);
        }

        // 2. Pastas simples e cópias, com o app aberto mas sem nada dele dentro.
        let (dir, gate, state, pack) = setup().await;
        let folder = root(&state, pack);
        contents(out, &folder);
        let file = dir.path().join("solto.txt");
        std::fs::write(&file, "a").unwrap();
        send(out, "arquivo solto", &file);
        let plain = dir.path().join("simples");
        simple(&plain);
        send(out, "pasta simples", &plain);
        let plain = dir.path().join("simples-outra-thread");
        simple(&plain);
        let mut text = String::new();
        let text = std::thread::spawn(move || {
            send(&mut text, "pasta simples, outra thread", &plain);
            text
        })
        .join()
        .unwrap();
        out.push_str(&text);
        let here = std::env::current_dir().unwrap().join("lixeira-diagnostico");
        simple(&here);
        writeln!(out, "disco do projeto: {}", here.display()).unwrap();
        if !send(out, "pasta simples no disco do projeto", &here) {
            std::fs::remove_dir_all(&here).unwrap();
        }
        for (name, git, keep) in [
            ("copia-fiel", true, true),
            ("copia-sem-so-leitura", true, false),
            ("copia-sem-git", false, true),
        ] {
            let target = dir.path().join(name);
            copy(&folder, &target, git, keep);
            send(out, name, &target);
        }

        // 3. A original com o app fechado: separa o que o app segura do que está no conteúdo.
        drop(state);
        drop(gate);
        busy(out, "app fechado", &folder);
        rename(out, "app fechado", &folder);
        if !send(out, "original, app fechado", &folder) {
            for path in tree(&folder).iter().skip(1) {
                if path.exists() {
                    let label = format!("parte {}", path.display());
                    send(out, &label, path);
                }
            }
        }
        panic!("{report}");
    }
}
