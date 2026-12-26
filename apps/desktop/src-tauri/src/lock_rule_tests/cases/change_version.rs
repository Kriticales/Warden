//! Trocar de versão, pela tela, pela proposta da IA e nas notas das versões que ela lê: casos do
//! pacote `trocar-versao-e-ia`.

use std::sync::Arc;

use serde_json::{Value, json};
use warden_ai::proposals::ProposalKind;
use warden_ai::tools::ToolSource as _;
use warden_core::PackId;
use warden_packwiz::Metafile;
use warden_versioning::{Identity, InitialPoint, Moment, PackRepo};

use super::{CONVERSATION, PROPOSAL, save_proposal, setup};
use crate::ai_tools::PackTools;
use crate::ai_tools::proposals::{apply, review};
use crate::commands::inventory::pack_root;
use crate::commands::versions_change::{
    change_impl, check_loader_impl, options_impl, plan_impl, set_loader_impl,
};
use crate::lock_rule_tests::gate::{Answer, NetGate};
use crate::lock_rule_tests::support::packwiz;
use crate::lock_rule_tests::templates::{Failure, no_network, to_the_end, uses_network};
use crate::state::AppState;

const MOD: &str = "mods/mod-0.pw.toml";
/// O primeiro pedido de Trocar de versão: o projeto do item.
const PROJECTS: (&str, &str) = ("GET", "/v2/projects");
/// As versões do projeto que servem para o pack.
const PROJECT_VERSIONS: (&str, &str) = ("GET", "/v2/project/PROJ0000/version");
/// Uma versão pelo ID: a escolhida, a instalada ou, no changelog, as que têm notas.
const VERSIONS: (&str, &str) = ("GET", "/v2/versions");

fn change_version() -> ProposalKind {
    ProposalKind::ChangeVersion {
        path: MOD.into(),
        version: "VNOVO000".into(),
    }
}

/// O projeto do mod do pack, com os campos que o cliente exige.
fn project() -> Value {
    let mut project: Value = serde_json::from_str(include_str!(
        "../../../../../../crates/warden-modrinth/tests/fixtures/http/2026-10-04-project-sodium.json"
    ))
    .unwrap();
    project["id"] = json!("PROJ0000");
    project["slug"] = json!("mod-0");
    project
}

fn version(id: &str, date: &str) -> Value {
    json!({
        "id": id, "project_id": "PROJ0000", "name": id, "version_number": id,
        "version_type": "release", "game_versions": ["1.20.1"], "loaders": ["fabric"],
        "date_published": date, "changelog": "",
        "files": [{
            "hashes": { "sha1": "1".repeat(40), "sha512": "cd".repeat(64) },
            "url": format!("https://cdn.modrinth.com/data/PROJ0000/{id}.jar"),
            "filename": format!("{id}.jar"), "primary": true, "size": 10
        }],
        "dependencies": []
    })
}

/// A versão nova e a instalada, como o Modrinth as lista.
fn versions() -> Value {
    json!([
        version("VNOVO000", "2026-03-01T00:00:00Z"),
        version("VERS0000", "2026-01-01T00:00:00Z")
    ])
}

fn answer(gate: &NetGate, (method, path): (&str, &str), body: &Value) {
    gate.answer(method, path, Answer::json(body));
}

/// Todas as respostas da conferência e da gravação. `on_installed` roda a cada pedido da versão
/// instalada, que não existe mais no Modrinth: por isso ela nunca vem do cache.
fn answer_all(gate: &NetGate, on_installed: impl Fn() + Send + Sync + 'static) {
    answer(gate, PROJECTS, &json!([project()]));
    answer(
        gate,
        PROJECT_VERSIONS,
        &json!([version("VNOVO000", "2026-03-01T00:00:00Z")]),
    );
    gate.answer_with(VERSIONS.0, VERSIONS.1, move |request| {
        if request.query.contains("VNOVO000") {
            return Answer::json(&json!([version("VNOVO000", "2026-03-01T00:00:00Z")]));
        }
        on_installed();
        Answer::json(&json!([]))
    });
}

/// O último pedido das opções: a trava solta só no primeiro não basta.
pub(crate) async fn item_version_options() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    answer(&gate, PROJECTS, &json!([project()]));
    answer(&gate, PROJECT_VERSIONS, &versions());
    let command = {
        let state = Arc::clone(&state);
        async move { options_impl(&state, pack, MOD).await }
    };
    uses_network(&state.locks, &gate, pack, VERSIONS, command).await
}

pub(crate) async fn item_version_plan() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    answer(&gate, PROJECTS, &json!([project()]));
    let command = {
        let state = Arc::clone(&state);
        async move { plan_impl(&state, pack, MOD, "VNOVO000").await }
    };
    uses_network(&state.locks, &gate, pack, VERSIONS, command).await
}

pub(crate) async fn item_version_change() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    packwiz(&state);
    let command = {
        let state = Arc::clone(&state);
        async move { change_impl(&state, pack, MOD, Some("VERS0000"), "VNOVO000").await }
    };
    uses_network(&state.locks, &gate, pack, PROJECTS, command).await
}

pub(crate) async fn item_version_change_versions() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    packwiz(&state);
    answer(&gate, PROJECTS, &json!([project()]));
    let command = {
        let state = Arc::clone(&state);
        async move { change_impl(&state, pack, MOD, Some("VERS0000"), "VNOVO000").await }
    };
    uses_network(&state.locks, &gate, pack, VERSIONS, command).await
}

fn saved(state: &AppState, pack: PackId) -> Metafile {
    let file = pack_root(state, pack).unwrap().join(MOD);
    Metafile::parse(&std::fs::read_to_string(file).unwrap())
        .unwrap()
        .value
}

/// Até o disco, sem nenhum pedido com a escrita na mão.
pub(crate) async fn item_version_change_to_the_end() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    packwiz(&state);
    answer_all(&gate, || {});
    let command = {
        let state = Arc::clone(&state);
        async move { change_impl(&state, pack, MOD, Some("VERS0000"), "VNOVO000").await }
    };
    let changed = to_the_end(&gate, pack, command).await?.unwrap();
    assert_eq!(changed.to_id, "VNOVO000");
    let ids = saved(&state, pack);
    assert_eq!(ids.modrinth_ids(), Some(("PROJ0000", "VNOVO000")));
    Ok(())
}

pub(crate) async fn loader_version_check() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    let command = async move { check_loader_impl(&state, pack, "0.16.14").await };
    let check = no_network(&gate, pack, command).await?.unwrap();
    assert_eq!(check.to, "0.16.14");
    assert_eq!(check.unchecked, ["Mod 0"]);
    Ok(())
}

pub(crate) async fn loader_version_set() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    let command = {
        let state = Arc::clone(&state);
        async move { set_loader_impl(&state, pack, "0.16.10", "0.16.14").await }
    };
    let set = no_network(&gate, pack, command).await?.unwrap();
    assert!(set.changed.changed);
    let root = pack_root(&state, pack).unwrap();
    let text = std::fs::read_to_string(root.join("pack.toml")).unwrap();
    assert!(text.contains("fabric = \"0.16.14\""), "{text}");
    Ok(())
}

async fn check(change: ProposalKind) -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    let command = {
        let state = Arc::clone(&state);
        async move {
            let root = pack_root(&state, pack).unwrap();
            PackTools::new(&state, pack, root, None)
                .check_proposal(&change)
                .await
        }
    };
    uses_network(&state.locks, &gate, pack, PROJECTS, command).await
}

pub(crate) async fn proposal_change_version() -> Result<(), Failure> {
    check(change_version()).await
}

pub(crate) async fn proposal_update_mod() -> Result<(), Failure> {
    check(ProposalKind::UpdateMod { path: MOD.into() }).await
}

pub(crate) async fn review_change_version() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    save_proposal(&state, pack, change_version());
    let command = {
        let state = Arc::clone(&state);
        async move { review(&state, pack, CONVERSATION, PROPOSAL).await }
    };
    uses_network(&state.locks, &gate, pack, PROJECTS, command).await
}

/// Para na conferência, antes de o código da prévia ser comparado.
pub(crate) async fn apply_change_version() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    save_proposal(&state, pack, change_version());
    let command = {
        let state = Arc::clone(&state);
        // Perto do limite do `clippy::large_futures`, que no Windows conta mais.
        async move { Box::pin(apply(&state, pack, CONVERSATION, PROPOSAL, "")).await }
    };
    uses_network(&state.locks, &gate, pack, PROJECTS, command).await
}

/// Liga o Histórico do pack, que o ponto de segurança exige.
fn init_history(state: &AppState, pack: PackId) -> PackRepo {
    let root = pack_root(state, pack).unwrap();
    PackRepo::init(
        &root,
        InitialPoint::Created,
        &Identity::for_pack("Autor", None),
        Moment::new(1_790_787_600, -180),
    )
    .unwrap();
    PackRepo::open(&root).unwrap()
}

/// A proposta, da conferência até o disco, com o ponto de segurança.
pub(crate) async fn apply_change_version_to_the_end() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    packwiz(&state);
    answer_all(&gate, || {});
    save_proposal(&state, pack, change_version());
    let history = init_history(&state, pack);
    let command = {
        let state = Arc::clone(&state);
        async move {
            let token = review(&state, pack, CONVERSATION, PROPOSAL).await?.token;
            Box::pin(apply(&state, pack, CONVERSATION, PROPOSAL, &token)).await
        }
    };
    let applied = to_the_end(&gate, pack, command).await?.unwrap();
    let ids = saved(&state, pack);
    assert_eq!(ids.modrinth_ids(), Some(("PROJ0000", "VNOVO000")));
    let points = history.safety_points().unwrap();
    assert_eq!(points.len(), 1);
    assert_eq!(applied.safety_point.as_ref(), Some(&points[0].name));
    Ok(())
}

/// A lista de mods da IA consulta os projetos antes, sem a trava: com a resposta dela, a fase
/// seguinte são as versões do projeto.
pub(crate) async fn tool_get_mod_changelog() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    gate.answer("GET", "/v2/projects", Answer::json(&json!([project()])));
    gate.answer("GET", "/v2/versions", Answer::json(&json!([])));
    let command = changelog(Arc::clone(&state), pack);
    uses_network(&state.locks, &gate, pack, PROJECT_VERSIONS, command).await
}

async fn changelog(state: Arc<AppState>, pack: PackId) -> Result<usize, String> {
    let root = pack_root(&state, pack).unwrap();
    PackTools::new(&state, pack, root, None)
        .call("get_mod_changelog", &json!({ "mod_id": "mod-0" }))
        .await
        .map(|output| output.items.len())
}

/// As notas usam a mesma rota das versões da lista de mods: ela só é presa depois que a lista e a
/// versão instalada, que fica no cache, foram respondidas.
pub(crate) async fn tool_get_mod_changelog_notes() -> Result<(), Failure> {
    let (_dir, gate, state, pack) = setup(1).await;
    answer(&gate, PROJECTS, &json!([project()]));
    let installed = json!([version("VERS0000", "2026-01-01T00:00:00Z")]);
    answer(&gate, VERSIONS, &installed);
    let command = changelog(Arc::clone(&state), pack);
    let hold_the_notes = async {
        gate.reached(PROJECT_VERSIONS.0, PROJECT_VERSIONS.1).await;
        gate.hold(VERSIONS.0, VERSIONS.1);
        answer(&gate, PROJECT_VERSIONS, &versions());
    };
    let (result, ()) = tokio::join!(
        uses_network(&state.locks, &gate, pack, VERSIONS, command),
        hold_the_notes
    );
    let requests = gate.requests();
    let notes = requests.last().map(|request| request.query.as_str());
    assert!(
        notes.is_some_and(|query| query.contains("VNOVO000")),
        "o pedido preso não é o das notas: {notes:?}"
    );
    result
}

mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use warden_core::CancellationToken;
    use warden_packwiz::Side;
    use warden_project::ProjectErrorCode;
    use warden_project::side::SideChoice;

    use super::*;
    use crate::commands::inventory::set_side_impl;
    use crate::error::AppError;

    /// Só para o teste não ficar preso com o defeito.
    const LIMIT: Duration = Duration::from_secs(20);

    /// Parar a conversa interrompe a consulta da proposta, que usava um cancelamento só dela.
    #[tokio::test]
    async fn parar_a_conversa_interrompe_a_consulta_da_troca() {
        for change in [
            change_version(),
            ProposalKind::UpdateMod { path: MOD.into() },
        ] {
            let (_dir, gate, state, pack) = setup(1).await;
            let cancel = CancellationToken::new();
            let checking = tokio::spawn({
                let (state, cancel) = (Arc::clone(&state), cancel.clone());
                async move {
                    let root = pack_root(&state, pack).unwrap();
                    PackTools::new(&state, pack, root, None)
                        .with_cancel(cancel)
                        .check_proposal(&change)
                        .await
                }
            });
            gate.reached(PROJECTS.0, PROJECTS.1).await;
            cancel.cancel();
            let ended = tokio::time::timeout(LIMIT, checking).await;
            ended
                .expect("a consulta continuou depois de cancelada")
                .unwrap()
                .unwrap_err();
        }
    }

    /// Mudar o lado enquanto a troca espera a loja: a mudança entra na hora e a troca a mantém.
    #[tokio::test]
    async fn mudar_o_lado_durante_a_consulta_nao_se_perde() {
        let (_dir, gate, state, pack) = setup(1).await;
        let changing = tokio::spawn({
            let state = Arc::clone(&state);
            async move { change_impl(&state, pack, MOD, Some("VERS0000"), "VNOVO000").await }
        });
        gate.reached(PROJECTS.0, PROJECTS.1).await;
        let cli = packwiz(&state);
        let paths = [MOD.to_owned()];
        tokio::time::timeout(
            LIMIT,
            set_side_impl(&state, &cli, pack, &paths, SideChoice::Client),
        )
        .await
        .expect("mudar o lado esperou a rede da troca")
        .unwrap();
        answer_all(&gate, || {});
        changing.await.unwrap().unwrap();
        let saved = saved(&state, pack);
        assert_eq!(saved.modrinth_ids(), Some(("PROJ0000", "VNOVO000")));
        assert_eq!(saved.side, Side::Client);
    }

    /// O item mudou depois da conferência: nada é gravado, nem o ponto no Histórico.
    #[tokio::test]
    async fn troca_recusada_nao_deixa_ponto_no_historico() {
        let (_dir, gate, state, pack) = setup(1).await;
        let file = pack_root(&state, pack).unwrap().join(MOD);
        let original = std::fs::read_to_string(&file).unwrap();
        let changed = original.replace("VERS0000", "VERSOUTRA");
        let asked = Arc::new(AtomicUsize::new(0));
        let edit_at = Arc::new(AtomicUsize::new(usize::MAX));
        answer_all(&gate, {
            let (asked, edit_at) = (Arc::clone(&asked), Arc::clone(&edit_at));
            let (file, changed) = (file.clone(), changed.clone());
            move || {
                if asked.fetch_add(1, Ordering::SeqCst) == edit_at.load(Ordering::SeqCst) {
                    std::fs::write(&file, &changed).unwrap();
                }
            }
        });
        save_proposal(&state, pack, change_version());
        let history = init_history(&state, pack);
        let token = review(&state, pack, CONVERSATION, PROPOSAL)
            .await
            .unwrap()
            .token;
        // Aplicar confere de novo, com os mesmos pedidos; o seguinte já é da gravação.
        edit_at.store(asked.load(Ordering::SeqCst) * 2, Ordering::SeqCst);
        let applied = Box::pin(apply(&state, pack, CONVERSATION, PROPOSAL, &token)).await;
        assert!(
            asked.load(Ordering::SeqCst) > edit_at.load(Ordering::SeqCst),
            "a gravação não consultou a versão instalada"
        );
        let points = history.safety_points().unwrap();
        assert!(points.is_empty(), "{points:?}");
        assert_eq!(
            applied.unwrap_err().code,
            AppError::new(ProjectErrorCode::PackChangedMeanwhile).code
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), changed);
    }

    #[tokio::test]
    async fn as_opcoes_soltam_o_pack_durante_as_versoes() {
        super::item_version_options().await.unwrap();
    }

    #[tokio::test]
    async fn o_plano_solta_o_pack_durante_as_versoes() {
        super::item_version_plan().await.unwrap();
    }

    #[tokio::test]
    async fn trocar_solta_o_pack_durante_o_projeto() {
        super::item_version_change().await.unwrap();
    }

    #[tokio::test]
    async fn trocar_solta_o_pack_durante_as_versoes() {
        super::item_version_change_versions().await.unwrap();
    }

    #[tokio::test]
    async fn trocar_grava_sem_rede() {
        super::item_version_change_to_the_end().await.unwrap();
    }

    #[tokio::test]
    async fn conferir_o_loader_nao_usa_a_rede() {
        super::loader_version_check().await.unwrap();
    }

    #[tokio::test]
    async fn trocar_o_loader_nao_usa_a_rede() {
        super::loader_version_set().await.unwrap();
    }

    #[tokio::test]
    async fn a_ia_confere_a_proposta_de_trocar_sem_prender_o_pack() {
        super::proposal_change_version().await.unwrap();
    }

    #[tokio::test]
    async fn a_ia_confere_a_proposta_de_atualizar_sem_prender_o_pack() {
        super::proposal_update_mod().await.unwrap();
    }

    #[tokio::test]
    async fn revisar_a_proposta_de_trocar_nao_prende_o_pack() {
        super::review_change_version().await.unwrap();
    }

    #[tokio::test]
    async fn aplicar_a_proposta_de_trocar_confere_de_novo_sem_prender_o_pack() {
        super::apply_change_version().await.unwrap();
    }

    #[tokio::test]
    async fn aplicar_a_proposta_de_trocar_grava_sem_rede() {
        super::apply_change_version_to_the_end().await.unwrap();
    }

    #[tokio::test]
    async fn as_versoes_do_changelog_nao_prendem_o_pack() {
        super::tool_get_mod_changelog().await.unwrap();
    }

    #[tokio::test]
    async fn as_notas_do_changelog_nao_prendem_o_pack() {
        super::tool_get_mod_changelog_notes().await.unwrap();
    }
}
