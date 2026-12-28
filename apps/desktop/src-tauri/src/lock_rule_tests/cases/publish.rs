//! Publicação no GitHub: casos do pacote `publicacao`.
//!
//! O GitHub inteiro responde pelo portão. O servidor git fala por linhas fixas do protocolo
//! (`pkt-line`): um repositório vazio ou com uma `main`, e o envio aceito.

use std::fmt::{Debug, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use secrecy::ExposeSecret as _;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::time::timeout;
use warden_ai::tools::ToolSource as _;
use warden_core::{CancellationToken, PackId};
use warden_packwiz::{CurseForgeFile, HashFormat, Metafile, ModrinthFile, Side};
use warden_project::transaction::PackTransaction;
use warden_secrets::{SecretKind, SecretString};
use warden_versioning::publish::{Published, PublishedVersion, ReplaceRemote};
use warden_versioning::{Identity, InitialPoint, Moment, PackRepo, SaveVersion, changelog};

use crate::ai_tools::PackTools;
use crate::commands::github::{GithubSetup, client, setup_impl, stored_link};
use crate::commands::inventory::pack_root;
use crate::commands::packs::trash_impl;
use crate::commands::publish::{
    PUBLISH_RUN, PublishPlan, PublishRunRequest, plan_impl, retry_release_impl, run_impl,
};
use crate::commands::versioning::{SAVE, SaveRequest, preview_core, save_core, set_final_impl};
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
async fn save_final<'a>(
    state: &AppState,
    pack: PackId,
    version: &str,
    extra: impl IntoIterator<Item = (&'a str, String)>,
) {
    let root = root(state, pack);
    let mut transaction = PackTransaction::new(root.clone());
    let config = format!("versao = \"{version}\"\n");
    transaction.write(CONFIG, config.into()).unwrap();
    for (path, text) in extra {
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
async fn setup_with<'a>(extra: impl IntoIterator<Item = (&'a str, String)>) -> Setup {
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
    setup_with([]).await
}

async fn publish(state: Arc<AppState>, pack: PackId) -> Result<Published, AppError> {
    publish_with(state, pack, String::new(), None).await
}

async fn publish_with(
    state: Arc<AppState>,
    pack: PackId,
    player_notes: String,
    replace_remote: Option<ReplaceRemote>,
) -> Result<Published, AppError> {
    let request = PublishRunRequest {
        include_mod_notes: false,
        version: "1.0.0".into(),
        player_notes,
        replace_remote,
        utc_offset_minutes: 0,
    };
    send(state, pack, request).await
}

/// Publica com a caixa "Incluir as notas dos mods" como pedida.
async fn publish_mod_notes(
    state: Arc<AppState>,
    pack: PackId,
    include_mod_notes: bool,
    player_notes: &str,
) -> Result<Published, AppError> {
    let request = PublishRunRequest {
        include_mod_notes,
        version: "1.0.0".into(),
        player_notes: player_notes.into(),
        replace_remote: None,
        utc_offset_minutes: 0,
    };
    send(state, pack, request).await
}

async fn send(
    state: Arc<AppState>,
    pack: PackId,
    request: PublishRunRequest,
) -> Result<Published, AppError> {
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

/// A Lixeira simulada move a pasta de uma vez: no Windows, um arquivo aberto lá dentro recusa.
pub(crate) async fn trash() -> Result<(), Failure> {
    let (dir, gate, state, pack) = setup().await;
    let folder = root(&state, pack);
    let trashed = dir.path().join("lixeira");
    let command = {
        let (state, trashed) = (Arc::clone(&state), trashed.clone());
        async move { trash_impl(&state, pack, "Vale", move_to(trashed)).await }
    };
    no_network(&gate, pack, command).await?.unwrap();
    assert!(!folder.exists());
    assert!(trashed.join("pack.toml").is_file());
    let versions = PackRepo::open(&trashed).unwrap().versions().unwrap();
    assert_eq!(versions.len(), 1);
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

/// Publica a 1.0.0 com a resposta do envio perdida: o GitHub passa a mostrar o commit e a tag
/// enviados, e nada fica registrado aqui. Devolve o commit.
async fn send_without_answer(gate: &NetGate, state: &Arc<AppState>, pack: PackId) -> String {
    answer_until(gate, PUSH);
    let lost = Answer::json(&json!({})).with_status(502);
    gate.answer(PUSH.0, PUSH.1, lost);
    let error = publish(Arc::clone(state), pack).await.unwrap_err();
    assert_eq!(code(&error), "GITHUB_FAILED");
    assert!(published(&root(state, pack)).is_empty());

    // Cada linha do pedido: o tamanho (4), o valor antigo, o novo e a referência.
    let request = gate.requests().pop().unwrap();
    let id_before = |end: usize| String::from_utf8(request.body[end - 40..end].to_vec()).unwrap();
    let tag_ref = b" refs/tags/v1.0.0";
    let tag_at = request
        .body
        .windows(tag_ref.len())
        .position(|bytes| bytes == tag_ref)
        .unwrap();
    let (commit, tag) = (id_before(85), id_before(tag_at));
    let refs = format!(
        "{}0000{}{}0000",
        pkt("# service=git-receive-pack\n"),
        pkt(&format!("{commit} refs/heads/main\0report-status\n")),
        pkt(&format!("{tag} refs/tags/v1.0.0\n")),
    );
    gate.answer(REFS.0, REFS.1, Answer::bytes(refs));
    commit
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
    let refused = timeout(FREE_LIMIT, trash_impl(&state, pack, "Outro", never_trash))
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
        let command = async move { trash_impl(&state, pack, "Outro", never_trash).await };
        let error = after_the_publication(&setup, command).await.unwrap_err();
        assert_eq!(code(&error), "TRASH_CONFIRMATION");
    }

    /// Entre o envio e o registro, o GitHub já tem a versão e este computador ainda não sabe.
    #[tokio::test]
    async fn previa_durante_o_envio_nao_diz_que_o_github_mudou() {
        let setup = setup().await;
        save_final(&setup.2, setup.3, "1.1.0", []).await;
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

    /// A chave que não pôde ser lida pode estar no pack: nada vai ao GitHub.
    #[tokio::test]
    async fn chave_que_o_cofre_nao_le_para_a_publicacao_antes_da_rede() {
        let (dir, gate, state, pack) = setup().await;
        std::fs::write(dir.path().join("cofre-de-teste/gemini-api-key"), [0xff]).unwrap();
        answer(&gate, &PUBLICATION);
        let error = publish(Arc::clone(&state), pack).await.unwrap_err();
        assert_eq!(code(&error), "VAULT_FAILED");
        assert_eq!(error.params["secret"], "gemini");
        assert!(gate.requests().is_empty(), "{}", gate.summary());
        assert!(published(&root(&state, pack)).is_empty());
    }

    /// Um token FALSO do GitHub, montado aqui.
    fn fake_token() -> String {
        format!("{}{}", ["gh", "p_"].concat(), "a1B2c3D4e5".repeat(4))
    }

    fn assert_stopped(error: &AppError, line: &str, state: &AppState, pack: PackId) {
        assert_eq!(code(error), "PUBLISH_SECRET_FOUND");
        assert_eq!(error.params["path"], "Notas para os jogadores");
        assert_eq!(error.params["line"], line);
        assert!(published(&root(state, pack)).is_empty());
    }

    /// W-08-2 achado 4: as notas vão para a Release, o `CHANGELOG.md` e a tag, num repositório
    /// público. Com algo que parece uma chave nelas, nada sai do computador.
    #[tokio::test]
    async fn chave_nas_notas_para_os_jogadores_para_antes_de_qualquer_envio() {
        let (_dir, gate, state, pack) = setup().await;
        answer(&gate, &PUBLICATION);
        let token = fake_token();
        let stored = state.secrets.current_values().unwrap();
        let stored = stored[0].expose_secret().replace('-', "\\-");
        let replace = ReplaceRemote {
            expected_main: None,
        };
        for (notes, replace) in [
            (format!("Atualizem.\nUsem {token} no servidor."), None),
            (format!("\n_{token}_"), None),
            (format!("\n{}", token.replace('_', "\\_")), None),
            (format!("\n{stored}"), None),
            // "Substituir o GitHub pelo que está aqui" publica pelo mesmo caminho.
            (format!("\n{token}"), Some(replace)),
        ] {
            let error = publish_with(Arc::clone(&state), pack, notes, replace)
                .await
                .unwrap_err();
            assert_stopped(&error, "2", &state, pack);
            let shown = serde_json::to_string(&error).unwrap();
            assert!(!shown.contains(&token[4..]), "o valor não vai à interface");
        }
        assert!(gate.requests().is_empty(), "{}", gate.summary());
    }

    /// Publicar de novo, depois de um envio que perdeu a resposta, também confere as notas.
    #[tokio::test]
    async fn publicar_de_novo_com_chave_nas_notas_nao_faz_pedido_nenhum() {
        let (_dir, gate, state, pack) = setup().await;
        send_without_answer(&gate, &state, pack).await;
        answer(&gate, &[FIND_RELEASE, RELEASE]);
        let before = gate.requests().len();
        let error = publish_with(Arc::clone(&state), pack, fake_token(), None)
            .await
            .unwrap_err();
        assert_stopped(&error, "1", &state, pack);
        assert_eq!(gate.requests().len(), before, "{}", gate.summary());
    }

    #[tokio::test]
    async fn notas_para_os_jogadores_sem_chave_vao_para_a_release() {
        let (_dir, gate, state, pack) = setup().await;
        answer(&gate, &PUBLICATION);
        let notes = "Façam **backup** dos mundos.\nO `task-force` agora é *opcional*.";
        let done = publish_with(Arc::clone(&state), pack, notes.into(), None)
            .await
            .unwrap();
        assert!(done.notes.starts_with(notes), "{}", done.notes);
        assert_eq!(count(&gate, PUSH), 1);
        assert_eq!(count(&gate, RELEASE), 1);
    }

    /// O GitHub recebeu a versão e a resposta se perdeu: a prévia reconhece o próprio envio, e
    /// publicar de novo só o registra.
    #[tokio::test]
    async fn previa_reconhece_o_envio_que_perdeu_a_resposta() {
        let (_dir, gate, state, pack) = setup().await;
        let sent = send_without_answer(&gate, &state, pack).await;
        let remote = plan(Arc::clone(&state), pack, "1.0.0")
            .await
            .unwrap()
            .remote
            .unwrap();
        assert!(remote.in_sync, "{remote:?}");
        assert_eq!(remote.remote_main.as_ref(), Some(&sent));

        answer(&gate, &[FIND_RELEASE, RELEASE]);
        publish(Arc::clone(&state), pack).await.unwrap();
        assert_eq!(count(&gate, PUSH), 1, "nada enviado de novo");
        assert_eq!(published(&root(&state, pack)).len(), 1);
    }

    /// O envio que está no GitHub é o da 1.0.0: publicar outra versão por cima continua sendo uma
    /// divergência.
    #[tokio::test]
    async fn previa_de_outra_versao_nao_aceita_o_envio_que_perdeu_a_resposta() {
        let (_dir, gate, state, pack) = setup().await;
        let sent = send_without_answer(&gate, &state, pack).await;
        save_final(&state, pack, "1.1.0", []).await;
        let remote = plan(state, pack, "1.1.0").await.unwrap().remote.unwrap();
        assert!(!remote.in_sync);
        assert_eq!(remote.remote_main, Some(sent));
    }
}

/// Lixeira simulada: a pasta passa a ser `target`. Uma tentativa só, para acusar quem a segura.
fn move_to(target: PathBuf) -> impl Fn(&Path) -> Result<(), String> + Send {
    move |folder| std::fs::rename(folder, &target).map_err(|error| error.to_string())
}

/// Para o nome errado: a recusa vem antes da Lixeira.
fn never_trash(_: &Path) -> Result<(), String> {
    panic!("chegou à Lixeira");
}

// Notas dos mods no que vai ao ar e a escolha da caixa (W-08; SPEC T31, CA-T31-04).

/// Um mod do Modrinth por nota ("Mod anotado", "Mod anotado 1"...) e o arquivo das notas.
fn noted_mods(notes: &[&str]) -> Vec<(String, String)> {
    let mut files = Vec::new();
    let mut entries = String::from("schemaVersion = 1\n");
    for (index, note) in notes.iter().enumerate() {
        let (slug, title, project) = match index {
            0 => ("anotado".into(), "Mod anotado".into(), "PROJNOTA".into()),
            n => (
                format!("anotado{n}"),
                format!("Mod anotado {n}"),
                format!("PROJNOTA{n}"),
            ),
        };
        let file = ModrinthFile {
            title,
            project_id: project,
            version_id: "VERSNOTA".into(),
            filename: format!("{slug}-1.0.0.jar"),
            url: format!("https://cdn.modrinth.com/data/{slug}/{slug}.jar"),
            hash_format: HashFormat::Sha512,
            hash: "ab".repeat(64),
        };
        writeln!(
            entries,
            "[items.\"mods/{slug}.pw.toml\"]\nproject = \"modrinth:{}\"\nnote = \"{note}\"",
            file.project_id
        )
        .unwrap();
        let metafile = Metafile::modrinth(&file, Side::Both).to_toml_string();
        files.push((format!("mods/{slug}.pw.toml"), metafile));
    }
    files.push((".warden/mods.toml".to_owned(), entries));
    files
}

/// A 1.0.0 com um mod a mais, e a nota dele.
async fn setup_with_note(note: &str) -> Setup {
    let files = noted_mods(&[note]);
    setup_with(
        files
            .iter()
            .map(|(path, text)| (path.as_str(), text.clone())),
    )
    .await
}

/// O texto da Release que chegou ao GitHub.
fn release_body(gate: &NetGate) -> String {
    let sent = gate
        .requests()
        .into_iter()
        .find(|request| request.method == RELEASE.0 && request.path == RELEASE.1)
        .expect("a Release não foi criada");
    let json: Value = serde_json::from_slice(&sent.body).unwrap();
    json["body"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn a_nota_do_mod_vai_para_o_github_so_com_a_caixa_marcada() {
    for include in [false, true] {
        let (_dir, gate, state, pack) = setup_with_note("Pedido dos jogadores").await;
        answer(&gate, &PUBLICATION);
        publish_mod_notes(Arc::clone(&state), pack, include, "")
            .await
            .unwrap();
        let body = release_body(&gate);
        assert!(body.contains("Mod anotado"), "{body}");
        assert_eq!(body.contains("Pedido dos jogadores"), include, "{body}");
    }
}

/// Chaves FALSAS nos formatos que a barreira conhece, montadas em pedaços para o detector de
/// segredos do repositório não acusar o teste.
fn fake_keys() -> [String; 9] {
    let run = |length: usize| "a1B2c3D4".chars().cycle().take(length).collect::<String>();
    let key = |prefix: [&str; 2], body: String| format!("{}{body}", prefix.concat());
    [
        key(["gh", "p_"], run(36)),
        key(["gh", "o_"], run(36)),
        key(["github", "_pat_"], format!("{}_{}", run(22), run(59))),
        key(["$2", "a$10$"], run(53)),
        key(["AI", "za"], format!("{}_{}", run(8), run(26))),
        key(["s", "k-"], run(48)),
        key(["s", "k-proj-"], format!("{}_{}", run(24), run(24))),
        key(["s", "k-ant-api03-"], format!("{}_{}", run(40), run(40))),
        key(["api", "_key="], run(24)),
    ]
}

/// O resumo escapa o `_` das notas (`ghp\_…`): a barreira tem de olhar o texto como foi escrito.
#[tokio::test]
async fn chave_escrita_na_nota_barra_a_publicacao_em_qualquer_formato() {
    let mut leaked = Vec::new();
    for key in fake_keys() {
        let (_dir, gate, state, pack) = setup_with_note(&format!("a chave é {key}")).await;
        answer(&gate, &PUBLICATION);
        let result = publish_mod_notes(Arc::clone(&state), pack, true, "").await;
        if result.is_ok() || count(&gate, PUSH) != 0 {
            leaked.push(key);
        }
    }
    assert!(leaked.is_empty(), "passaram pela barreira: {leaked:?}");
}

#[tokio::test]
async fn chave_na_nota_ou_no_recado_barra_a_publicacao_e_diz_onde() {
    // Um token do GitHub falso, com o `_` que o Markdown do resumo escapa.
    let [token, ..] = fake_keys();
    let (_dir, gate, state, pack) = setup_with_note(&token).await;
    answer(&gate, &PUBLICATION);

    let error = publish_mod_notes(Arc::clone(&state), pack, true, "")
        .await
        .unwrap_err();
    assert_eq!(code(&error), "PUBLISH_SECRET_IN_MOD_NOTE");
    assert_eq!(error.params["name"], "Mod anotado");
    assert!(gate.requests().is_empty(), "{}", gate.summary());

    let message = format!("Atualizem.\n{token}");
    let error = publish_mod_notes(Arc::clone(&state), pack, true, &message)
        .await
        .unwrap_err();
    assert_eq!(code(&error), "PUBLISH_SECRET_FOUND");
    assert_eq!(error.params["path"], "Notas para os jogadores");
    assert_eq!(error.params["line"], "2");
    assert!(gate.requests().is_empty(), "{}", gate.summary());

    // Com a caixa desmarcada a nota não vai, e a publicação segue.
    publish_mod_notes(Arc::clone(&state), pack, false, "")
        .await
        .unwrap();
    assert!(!release_body(&gate).contains("ghp"));
}

#[tokio::test]
async fn a_ultima_escolha_da_caixa_das_notas_fica_no_packs_json() {
    let (dir, gate, state, pack) = setup().await;
    answer(&gate, &[NAMES]);
    assert!(!preview_core(&state, pack).await.unwrap().include_mod_notes);

    for (version, include) in [("1.1.0", true), ("1.2.0", false)] {
        let mut transaction = PackTransaction::new(root(&state, pack));
        let config = format!("salvar = \"{version}\"\n");
        transaction.write(CONFIG, config.into()).unwrap();
        transaction
            .commit(&packwiz(&state), &CancellationToken::new())
            .await
            .unwrap();
        let request = SaveRequest {
            include_mod_notes: include,
            version: version.into(),
            notes: String::new(),
            mark_final: false,
            utc_offset_minutes: 0,
        };
        let handle = state.operations.start(SAVE, Some(pack), false);
        let saved = save_core(
            &state,
            &packwiz(&state),
            pack,
            &request,
            Moment::now_utc(),
            &handle,
        )
        .await;
        handle.finish(saved).unwrap();
        let preview = preview_core(&state, pack).await.unwrap();
        assert_eq!(preview.include_mod_notes, include, "{version}");
        let registry = std::fs::read_to_string(packs_json(dir.path())).unwrap();
        assert!(registry.contains("includeModNotes"), "{registry}");
    }
}

// A chave na nota também não sai para a IA (W-08, segunda revisão, achado 1).

/// Um valor FALSO no cofre de teste, com caracteres que o Markdown escapa e sem forma de chave:
/// só o cofre o reconhece.
const VAULT_VALUE: &str = "valor_falso-do_cofre-para-o-teste-0123";

fn store_vault_value(state: &AppState) {
    let value = SecretString::from(VAULT_VALUE.to_owned());
    state.secrets.set(SecretKind::Anthropic, &value).unwrap();
}

/// Se sobrou na saída algum pedaço do corpo de uma chave falsa ou do valor do cofre.
fn shows_a_secret(text: &str) -> bool {
    text.contains("B2c3") || text.contains("cofre")
}

#[tokio::test]
async fn a_chave_na_nota_nao_vai_para_a_ia_pelo_historico() {
    let (_dir, gate, state, pack) = setup().await;
    store_vault_value(&state);
    answer(&gate, &[NAMES]);
    // O `list_mods` completa os itens no Modrinth: sem resposta, o teste esperaria o tempo todo.
    gate.answer("GET", "/v2/projects", Answer::json(&json!([])));
    let mut keys: Vec<String> = fake_keys().into();
    keys.push(VAULT_VALUE.to_owned());
    let notes: Vec<&str> = keys.iter().map(String::as_str).collect();
    let mut transaction = PackTransaction::new(root(&state, pack));
    for (path, text) in noted_mods(&notes) {
        transaction.write(&path, text.into()).unwrap();
    }
    transaction
        .commit(&packwiz(&state), &CancellationToken::new())
        .await
        .unwrap();
    let request = SaveRequest {
        include_mod_notes: true,
        version: "1.1.0".into(),
        notes: String::new(),
        mark_final: false,
        utc_offset_minutes: 0,
    };
    let handle = state.operations.start(SAVE, Some(pack), false);
    let when = Moment::now_utc();
    let saved = save_core(&state, &packwiz(&state), pack, &request, when, &handle).await;
    handle.finish(saved).unwrap();

    let tools = PackTools::new(&state, pack, root(&state, pack), None);
    for tool in ["get_history", "list_mods"] {
        let output = tools.call(tool, &json!({})).await.unwrap();
        let shown: Vec<&str> = output.items.iter().map(|item| item.text.as_str()).collect();
        let shown = shown.join("\n");
        // Os mods estão na saída; as chaves deles, não.
        assert!(shown.contains("Mod anotado 9"), "{tool}: {shown}");
        assert!(!shows_a_secret(&shown), "{tool}: {shown}");
    }
}

/// Cada chave falsa (e o valor do cofre) escrita de cada jeito: nada dela chega à IA, nem pela
/// nota (`list_mods`) nem pela mensagem da versão, que a guarda com o escape (`get_history`).
#[tokio::test]
async fn a_marcacao_nao_faz_a_chave_da_nota_chegar_a_ia() {
    let (_dir, _gate, state, pack) = setup().await;
    store_vault_value(&state);
    let tools = PackTools::new(&state, pack, root(&state, pack), None);
    let mut keys: Vec<String> = fake_keys().into();
    keys.push(VAULT_VALUE.to_owned());
    let mut passed = Vec::new();
    for (number, key) in keys.iter().enumerate() {
        let at = key.find(['_', '-', '$']).unwrap_or(2);
        let (head, tail) = key.split_at(at);
        let mark = u32::from(tail.chars().next().unwrap());
        let forms = [
            key.clone(),
            format!("_{key}_"),
            format!("__{key}__"),
            format!("minha_{key}"),
            key.replace('_', "\\_"),
            key.replace('-', "\\-"),
            key.replace('$', "\\$"),
            format!("{head}&#{mark};{}", &tail[1..]),
            format!("{}\u{200B}{}", &key[..12], &key[12..]),
            format!("{}****{}", &key[..12], &key[12..]),
        ];
        for (index, form) in forms.iter().enumerate() {
            let note = tools.written_by_user(&format!("a chave é {form}"));
            let line = format!("- Mod 1.0: {}", changelog::escape_markdown(form));
            let message = format!("### Mods adicionados\n{line}");
            let history = tools.version_summary(&message);
            for (tool, shown) in [("list_mods", note), ("get_history", history)] {
                if shows_a_secret(&shown) {
                    passed.push(format!("chave {number}, forma {index}, {tool}"));
                }
            }
        }
    }
    assert_eq!(passed, Vec::<String>::new());
    let plain = "Fazenda de ferro (v2): peçam no grupo_de_jogo";
    assert_eq!(tools.written_by_user(plain), plain);
}

/// O `packs.json` do estado de teste, onde quer que ele o tenha posto.
fn packs_json(folder: &Path) -> PathBuf {
    let mut pending = vec![folder.to_path_buf()];
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path.file_name().is_some_and(|name| name == "packs.json") {
                return path;
            }
        }
    }
    panic!("sem packs.json");
}
