//! "Voltar para esta versão" e pontos de segurança (SPEC T17; CA-T17-01 a CA-T17-03).
//!
//! A falha no meio é provada de dois jeitos: com os pontos de falha da `warden-core`
//! (feature `fault-injection`), em cada passo da preparação e da aplicação, e no Windows com
//! um arquivo aberto de verdade por outro "programa" sem compartilhamento.

#![allow(linker_messages)]
// libgit2 no MSVC exporta símbolos; veja o relatório da V-01
// Auxiliares fora de `#[test]`: falhar com pânico reprova o teste que chamou.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;
use std::fs;

use common::{TestPack, at, git_status, identity, raw};
use warden_core::{DomainError as _, fault};
use warden_packwiz::Side;
use warden_packwiz::hygiene::gitignore_template;
use warden_versioning::{
    Error, PackRepo, RestoreTarget, SAFETY_REF_PREFIX, SafetyReason, SaveVersion, Snapshot,
};

fn save(repo: &PackRepo, version: &str, minutes: i64) {
    repo.save_version(&SaveVersion {
        version,
        tag_message: version,
        identity: &identity(),
        when: at(minutes),
        mark_final: false,
    })
    .unwrap();
}

fn restore(
    repo: &PackRepo,
    version: &str,
    minutes: i64,
) -> Result<warden_versioning::RestoreReport, Error> {
    repo.restore(
        &RestoreTarget::Version(version.to_owned()),
        &identity(),
        at(minutes),
    )
}

/// Versão 1.0.0 com mods, configs com acento e espaço, CRLF e um arquivo binário; depois um
/// estado bem diferente (itens trocados, arquivos novos em pastas novas, apagados).
fn pack_with_two_states() -> (TestPack, PackRepo, BTreeMap<String, String>) {
    let (pack, repo) = TestPack::versioned();
    pack.add_modrinth("sodium", "Sodium", "AANobbMI", "v1", Side::Client);
    pack.add_curseforge("jei", "Just Enough Items", 238_222, 1000, Side::Both);
    pack.write(
        "config/ação.toml",
        "opção = \"sim\"\r\nlinha = 2\r\n".as_bytes(),
    );
    pack.write("config/meu mod/opções da tela.json", b"{\"a\": 1}\n");
    pack.write("mods/local mod.jar", &[0u8, 159, 146, 150, 255, 0, 13, 10]);
    pack.write("kubejs/server_scripts/receitas.js", b"// receitas\n");
    save(&repo, "1.0.0", 1);
    let version_1 = pack.hashes();

    pack.add_modrinth("sodium", "Sodium", "AANobbMI", "v2", Side::Client);
    pack.remove("mods/jei.pw.toml");
    pack.add_modrinth("lithium", "Lithium", "gvQqBUqZ", "l1", Side::Both);
    pack.write("config/ação.toml", "opção = \"não\"\r\n".as_bytes());
    pack.remove("config/meu mod/opções da tela.json");
    pack.write("config/novo/fundo/arquivo novo.txt", b"novo\n");
    pack.write("kubejs/server_scripts/receitas.js", b"// receitas 2\n");
    save(&repo, "1.1.0", 2);
    // E alterações não salvas por cima.
    pack.write("config/rascunho.toml", b"rascunho = true\n");
    pack.write("mods/local mod.jar", b"outro jar");
    (pack, repo, version_1)
}

/// Arquivos ignorados que a restauração nunca toca.
fn write_ignored(pack: &TestPack) {
    pack.write("logs/latest.log", b"log do jogo");
    pack.write("saves/Mundo/level.dat", b"mundo");
    pack.write("options.txt.bak", b"ignorado por *.bak");
}

fn without_ignored(mut hashes: BTreeMap<String, String>) -> BTreeMap<String, String> {
    hashes.retain(|path, _| {
        !path.starts_with("logs/") && !path.starts_with("saves/") && path != "options.txt.bak"
    });
    hashes
}

#[test]
fn ca_t17_01_voltar_restaura_a_arvore_exata_e_remove_o_que_veio_depois() {
    let (pack, repo, version_1) = pack_with_two_states();
    write_ignored(&pack);
    let ignored_before: BTreeMap<String, String> = pack
        .hashes()
        .into_iter()
        .filter(|(path, _)| {
            without_ignored(BTreeMap::from([(path.clone(), String::new())])).is_empty()
        })
        .collect();
    let head_before = repo.head_id().unwrap();
    let branch_before = repo.branch_name().unwrap();

    let report = restore(&repo, "1.0.0", 3).unwrap();

    let after = pack.hashes();
    assert_eq!(
        without_ignored(after.clone()),
        version_1,
        "árvore diferente da versão 1.0.0"
    );
    for (path, hash) in &ignored_before {
        assert_eq!(
            after.get(path),
            Some(hash),
            "arquivo ignorado mudou: {path}"
        );
    }
    // Bytes exatos, inclusive CRLF e binário.
    assert_eq!(
        pack.read("config/ação.toml"),
        "opção = \"sim\"\r\nlinha = 2\r\n".as_bytes()
    );
    assert_eq!(
        pack.read("mods/local mod.jar"),
        [0u8, 159, 146, 150, 255, 0, 13, 10]
    );
    // Pastas que ficaram vazias somem; as que a versão tinha voltam.
    assert!(!pack.exists("config/novo"));
    assert!(pack.exists("config/meu mod/opções da tela.json"));
    assert!(
        report
            .deleted
            .contains(&"config/novo/fundo/arquivo novo.txt".to_owned())
    );
    assert!(report.deleted.contains(&"config/rascunho.toml".to_owned()));
    assert!(report.deleted.contains(&"mods/lithium.pw.toml".to_owned()));
    assert!(report.written.contains(&"mods/jei.pw.toml".to_owned()));
    assert!(report.leftover_temp_files.is_empty());
    // Nenhum temporário sobrou.
    assert!(
        after.keys().all(|path| !path.ends_with(".warden-tmp")),
        "{after:?}"
    );
    // Histórico intacto: branch e HEAD não se movem.
    assert_eq!(repo.head_id().unwrap(), head_before);
    assert_eq!(repo.branch_name().unwrap(), branch_before);
    assert_eq!(repo.versions().unwrap().len(), 2);
    // E agora "Salvar versão" cria uma versão nova a partir dali.
    assert!(!repo.unsaved_changes().unwrap().is_empty());
    save(&repo, "1.2.0", 4);
    assert!(git_status(&pack).is_empty());
    let git = raw(&pack);
    let tree_v1 = git
        .find_reference("refs/tags/v1.0.0")
        .unwrap()
        .peel_to_tree()
        .unwrap()
        .id();
    assert_eq!(git.head().unwrap().peel_to_tree().unwrap().id(), tree_v1);
}

#[test]
fn ca_t17_03_estado_anterior_volta_pelo_ponto_de_seguranca() {
    let (pack, repo, version_1) = pack_with_two_states();
    let before = pack.hashes();

    let report = restore(&repo, "1.0.0", 3).unwrap();
    let point = &report.safety_point;
    assert_eq!(point.reason, "antes de voltar para 1.0.0");
    assert_eq!(point.created_at, "2026-10-01T12:03:00-03:00");
    assert_eq!(point.name, "20261001T150300Z-voltar-1.0.0");
    let git = raw(&pack);
    let reference = git
        .find_reference(&format!("{SAFETY_REF_PREFIX}{}", point.name))
        .unwrap();
    assert_eq!(reference.target().unwrap().to_string(), point.commit);
    // O ponto de segurança guarda até as alterações não salvas.
    let commit = reference.peel_to_commit().unwrap();
    assert_eq!(
        commit.message().unwrap(),
        "Ponto de segurança: antes de voltar para 1.0.0"
    );
    assert_eq!(
        commit.parent_id(0).unwrap().to_string(),
        repo.head_id().unwrap().unwrap()
    );
    assert!(
        commit
            .tree()
            .unwrap()
            .get_path(std::path::Path::new("config/rascunho.toml"))
            .is_ok()
    );
    assert_eq!(repo.safety_points().unwrap(), vec![point.clone()]);

    let recovered = repo
        .restore(
            &RestoreTarget::SafetyPoint(point.name.clone()),
            &identity(),
            at(4),
        )
        .unwrap();
    assert_eq!(pack.hashes(), before);
    // Recuperar também guardou o estado de antes (a versão 1.0.0) num ponto novo.
    assert!(
        recovered
            .safety_point
            .reason
            .starts_with("antes de recuperar o ponto de segurança de 2026-10-01T12:03:00")
    );
    let points = repo.safety_points().unwrap();
    assert_eq!(points.len(), 2);
    assert_eq!(points[0], recovered.safety_point);
    let back = repo
        .restore(
            &RestoreTarget::SafetyPoint(points[0].name.clone()),
            &identity(),
            at(5),
        )
        .unwrap();
    assert!(!back.written.is_empty());
    assert_eq!(pack.hashes(), version_1);
}

/// Estado completo da pasta e do histórico, para provar que uma falha não mudou nada.
fn full_state(
    pack: &TestPack,
    repo: &PackRepo,
) -> (
    BTreeMap<String, String>,
    Vec<String>,
    Option<String>,
    Vec<String>,
) {
    let tags: Vec<String> = repo
        .versions()
        .unwrap()
        .into_iter()
        .map(|v| v.commit)
        .collect();
    (pack.hashes(), pack.dirs(), repo.head_id().unwrap(), tags)
}

#[test]
fn ca_t17_02_falha_em_qualquer_passo_deixa_o_pack_como_estava() {
    let (pack, repo, _version_1) = pack_with_two_states();
    write_ignored(&pack);
    let before = full_state(&pack, &repo);

    // Conta os passos de uma restauração que dá certo, num pack igual.
    let (probe_pack, probe_repo, _) = pack_with_two_states();
    let apply_probe = fault::arm_after("versioning.restore.apply", usize::MAX);
    let stage_probe = fault::arm_after("versioning.restore.stage", usize::MAX);
    restore(&probe_repo, "1.0.0", 3).unwrap();
    let apply_steps = fault::hits("versioning.restore.apply");
    let stage_steps = fault::hits("versioning.restore.stage");
    drop((apply_probe, stage_probe, probe_pack));
    assert!(
        apply_steps >= 8,
        "poucos passos para o teste valer: {apply_steps}"
    );
    assert!(stage_steps >= 4, "{stage_steps}");

    for step in 0..stage_steps {
        let _guard = fault::arm_after("versioning.restore.stage", step);
        let error = restore(&repo, "1.0.0", 3).unwrap_err();
        assert!(
            matches!(error, Error::Core(_)),
            "preparação {step}: {error}"
        );
        assert_eq!(full_state(&pack, &repo), before, "preparação {step}");
    }
    for step in 0..apply_steps {
        let _guard = fault::arm_after("versioning.restore.apply", step);
        let error = restore(&repo, "1.0.0", 3).unwrap_err();
        assert!(matches!(error, Error::Core(_)), "aplicação {step}: {error}");
        assert_eq!(full_state(&pack, &repo), before, "aplicação {step}");
    }
    // Cada tentativa deixou o seu ponto de segurança (o estado de antes, intacto).
    let points = repo.safety_points().unwrap();
    assert_eq!(points.len(), stage_steps + apply_steps);
    // E depois de tudo, a restauração normal funciona.
    restore(&repo, "1.0.0", 4).unwrap();
}

#[test]
fn desfazer_que_tambem_falha_aponta_o_ponto_de_seguranca() {
    let (pack, repo, _) = pack_with_two_states();
    let before = pack.hashes();
    // Falha no 5º passo da aplicação e no primeiro passo do desfazer: a reserva não volta
    // por renomeação, então o arquivo é regravado a partir do ponto de segurança.
    let _apply = fault::arm_after("versioning.restore.apply", 4);
    let _rollback = fault::arm_after("versioning.restore.rollback", 0);
    let error = restore(&repo, "1.0.0", 3).unwrap_err();
    let hashes = pack.hashes();
    let relevant: BTreeMap<_, _> = hashes
        .into_iter()
        .filter(|(path, _)| !path.ends_with(".warden-tmp"))
        .collect();
    match &error {
        // O desfazer recuperou tudo pelo ponto de segurança.
        Error::Core(_) => assert_eq!(relevant, before),
        Error::RollbackFailed {
            safety_point,
            paths,
            ..
        } => {
            assert!(!paths.is_empty());
            assert!(repo.safety_point(safety_point).is_ok());
            assert_eq!(error.params()["safetyPoint"], *safety_point);
        }
        other => panic!("erro inesperado: {other}"),
    }
}

#[test]
fn desfazer_sem_saida_devolve_rollback_failed() {
    let (pack, repo, _) = pack_with_two_states();
    // Um arquivo novo é posto no lugar (passo de gravação) e a falha vem depois; o desfazer
    // não consegue apagar o arquivo novo (falha injetada em todos os passos do desfazer).
    let _apply = fault::arm_after("versioning.restore.apply", 7);
    let _rollback = fault::arm_after("versioning.restore.rollback", 0);
    let error = restore(&repo, "1.0.0", 3).unwrap_err();
    // O primeiro passo desfeito é o último aplicado; com a falha injetada, ele não volta.
    let Error::RollbackFailed {
        safety_point,
        paths,
        source,
    } = &error
    else {
        panic!("esperava RollbackFailed: {error}");
    };
    assert_eq!(paths.len(), 1, "{paths:?}");
    assert!(matches!(**source, Error::Core(_)));
    assert!(repo.safety_point(safety_point).is_ok());
    assert!(!error.retryable());
    // Recuperar pelo ponto de segurança devolve o estado de antes.
    let point = repo.safety_point(safety_point).unwrap();
    repo.restore(&RestoreTarget::SafetyPoint(point.name), &identity(), at(9))
        .unwrap();
    assert!(pack.exists("config/rascunho.toml"));
    assert_eq!(pack.read("mods/local mod.jar"), b"outro jar");
}

#[cfg(windows)]
#[test]
fn arquivo_aberto_por_outro_programa_nao_deixa_nada_pela_metade() {
    use std::os::windows::fs::OpenOptionsExt as _;

    let (pack, repo, _) = pack_with_two_states();
    let before = full_state(&pack, &repo);
    // O "jogo" abre um config que a restauração precisa trocar, sem compartilhar nada
    // (nem leitura, nem remoção): renomear e apagar falham com violação de compartilhamento.
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(pack.path("kubejs/server_scripts/receitas.js"))
        .unwrap();
    let error = restore(&repo, "1.0.0", 3).unwrap_err();
    drop(held);

    assert!(
        matches!(&error, Error::FileInUse { path, .. } if path == "kubejs/server_scripts/receitas.js"),
        "{error}"
    );
    assert_eq!(error.params()["path"], "kubejs/server_scripts/receitas.js");
    assert!(error.retryable());
    assert_eq!(full_state(&pack, &repo), before);
    // Fechado o "jogo", a mesma restauração funciona.
    restore(&repo, "1.0.0", 4).unwrap();
}

#[cfg(windows)]
#[test]
fn arquivo_somente_leitura_e_substituido_e_a_reserva_apagada() {
    let (pack, repo, version_1) = pack_with_two_states();
    let path = pack.path("config/ação.toml");
    let mut permissions = fs::metadata(&path).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&path, permissions).unwrap();
    let report = restore(&repo, "1.0.0", 3).unwrap();
    assert!(
        report.leftover_temp_files.is_empty(),
        "{:?}",
        report.leftover_temp_files
    );
    assert_eq!(pack.hashes(), version_1);
}

#[test]
fn voltar_para_versao_inexistente_nao_mexe_em_nada() {
    let (pack, repo, _) = pack_with_two_states();
    let before = full_state(&pack, &repo);
    assert!(matches!(
        restore(&repo, "7.0.0", 3).unwrap_err(),
        Error::VersionNotFound { .. }
    ));
    assert!(matches!(
        repo.restore(
            &RestoreTarget::SafetyPoint("nao-existe".into()),
            &identity(),
            at(3)
        )
        .unwrap_err(),
        Error::SafetyPointNotFound { .. }
    ));
    assert_eq!(full_state(&pack, &repo), before);
    assert!(repo.safety_points().unwrap().is_empty());
}

#[test]
fn voltar_com_historico_em_estado_especial_e_recusado() {
    let (pack, repo, _) = pack_with_two_states();
    let head = repo.head_id().unwrap().unwrap();
    fs::write(pack.path(".git/MERGE_HEAD"), format!("{head}\n")).unwrap();
    assert!(matches!(
        restore(&repo, "1.0.0", 3).unwrap_err(),
        Error::RepoBusy { .. }
    ));
    assert!(repo.safety_points().unwrap().is_empty());
}

#[test]
fn voltar_para_a_versao_atual_sem_mudancas() {
    let (pack, repo) = TestPack::versioned();
    pack.write("config/a.toml", b"a = 1\n");
    save(&repo, "1.0.0", 1);
    let before = pack.hashes();
    let report = restore(&repo, "1.0.0", 2).unwrap();
    assert!(report.written.is_empty() && report.deleted.is_empty());
    assert_eq!(pack.hashes(), before);
}

#[test]
fn arquivo_no_lugar_de_uma_pasta_e_pasta_no_lugar_de_um_arquivo() {
    let (pack, repo) = TestPack::versioned();
    pack.write("config/x", b"arquivo x\n");
    save(&repo, "1.0.0", 1);
    let version_1 = pack.hashes();
    pack.remove("config/x");
    pack.write("config/x/dentro.toml", b"agora x e pasta\n");
    save(&repo, "1.1.0", 2);
    let version_2 = pack.hashes();

    restore(&repo, "1.0.0", 3).unwrap();
    assert_eq!(pack.hashes(), version_1);
    restore(&repo, "1.1.0", 4).unwrap();
    assert_eq!(pack.hashes(), version_2);
}

#[test]
fn line_endings_seguem_o_gitattributes_mesmo_com_autocrlf_no_repositorio() {
    let (pack, repo) = TestPack::versioned();
    // Mesmo que alguém ligue o autocrlf neste repositório, o `* -text` do pack manda.
    raw(&pack)
        .config()
        .unwrap()
        .set_bool("core.autocrlf", true)
        .unwrap();
    pack.write("config/crlf.cfg", b"a=1\r\nb=2\r\n");
    pack.write("config/lf.cfg", b"a=1\nb=2\n");
    pack.write("config/misto.cfg", b"a=1\r\nb=2\n");
    save(&repo, "1.0.0", 1);
    let version_1 = pack.hashes();
    let git = raw(&pack);
    let tree = git.head().unwrap().peel_to_tree().unwrap();
    let blob = |path: &str| {
        tree.get_path(std::path::Path::new(path))
            .unwrap()
            .to_object(&git)
            .unwrap()
            .peel_to_blob()
            .unwrap()
            .content()
            .to_vec()
    };
    assert_eq!(blob("config/crlf.cfg"), b"a=1\r\nb=2\r\n");
    assert_eq!(blob("config/misto.cfg"), b"a=1\r\nb=2\n");
    pack.write("config/crlf.cfg", b"mudou\n");
    pack.remove("config/lf.cfg");
    restore(&repo, "1.0.0", 2).unwrap();
    assert_eq!(pack.hashes(), version_1);
}

#[test]
fn ponto_de_seguranca_avulso_nao_mexe_em_nada() {
    let (pack, repo, _) = pack_with_two_states();
    let before = full_state(&pack, &repo);
    let index_before = fs::read(pack.path(".git/index")).unwrap();
    let first = repo
        .create_safety_point(&SafetyReason::RemoveItems { count: 3 }, &identity(), at(7))
        .unwrap();
    // Mesmo segundo e mesmo motivo: nome com sufixo, sem sobrescrever.
    let second = repo
        .create_safety_point(&SafetyReason::RemoveItems { count: 3 }, &identity(), at(7))
        .unwrap();
    assert_eq!(first.name, "20261001T150700Z-remover-3");
    assert_eq!(second.name, "20261001T150700Z-remover-3-2");
    assert_eq!(first.reason, "antes de remover 3 itens");
    assert_eq!(full_state(&pack, &repo), before);
    assert_eq!(fs::read(pack.path(".git/index")).unwrap(), index_before);
    assert!(git_status(&pack).contains(&"config/rascunho.toml".to_owned()));
    assert_eq!(repo.safety_point(&first.name).unwrap(), first);
    assert_eq!(repo.safety_points().unwrap().len(), 2);
}

/// O `.gitignore` que o Warden gera, sem as linhas em `rules` (um pack antigo ou importado).
fn gitignore_without(rules: &[&str]) -> Vec<u8> {
    let template = gitignore_template();
    for rule in rules {
        assert!(template.lines().any(|line| line == *rule), "{rule}");
    }
    template
        .lines()
        .filter(|line| !rules.contains(line))
        .flat_map(|line| [line, "\n"])
        .collect::<String>()
        .into_bytes()
}

fn recover(repo: &PackRepo, point: &str, minutes: i64) -> warden_versioning::RestoreReport {
    repo.restore(
        &RestoreTarget::SafetyPoint(point.to_owned()),
        &identity(),
        at(minutes),
    )
    .unwrap()
}

/// Conteúdo de um arquivo guardado num ponto de segurança.
fn kept(repo: &PackRepo, point: &str, path: &str) -> Option<Vec<u8>> {
    repo.read_file_at(&Snapshot::SafetyPoint(point.to_owned()), path)
        .unwrap()
}

/// versioning-4: a 1.0.0 é de antes da regra `/saves/`. Voltar para ela e recuperar o estado
/// anterior não tira os mundos da pasta nem os copia para dentro do `.git`.
#[test]
fn recuperar_nao_tira_o_que_o_gitignore_do_destino_ignora() {
    let (pack, repo) = TestPack::versioned();
    pack.write(".gitignore", &gitignore_without(&["/saves/"]));
    pack.write("config/a.toml", b"a = 1\n");
    save(&repo, "1.0.0", 1);
    pack.write(".gitignore", gitignore_template().as_bytes());
    pack.write("config/a.toml", b"a = 2\n");
    save(&repo, "1.1.0", 2);
    pack.write("saves/Mundo/level.dat", b"mundo do dono");
    let before = pack.hashes();

    let back = restore(&repo, "1.0.0", 3).unwrap();
    assert_eq!(pack.read("saves/Mundo/level.dat"), b"mundo do dono");
    // Um arquivo novo que a regra não cobre continua saindo (a árvore fica exata).
    pack.write("config/novo.toml", b"novo = true\n");
    let recovered = recover(&repo, &back.safety_point.name, 4);

    assert_eq!(recovered.deleted, ["config/novo.toml"]);
    assert_eq!(pack.hashes(), before);
    assert!(repo.unsaved_changes().unwrap().is_empty());
    let point = &recovered.safety_point.name;
    assert_eq!(kept(&repo, point, "saves/Mundo/level.dat"), None);
    assert_eq!(
        kept(&repo, point, "config/novo.toml").as_deref(),
        Some(b"novo = true\n".as_slice())
    );
    let blob = git2::Oid::hash_object(git2::ObjectType::Blob, b"mundo do dono").unwrap();
    assert!(
        !raw(&pack).odb().unwrap().exists(blob),
        "o mundo foi copiado para dentro do .git"
    );
}

/// versioning-4: 0.9.0 e 1.0.0 são de antes da regra `/saves/`, que só a última versão tem. Voltar
/// de uma para a outra, ou para um ponto de segurança tirado nesse estado, não tira os mundos da
/// pasta nem os copia para dentro do `.git`.
#[test]
fn voltar_duas_vezes_nao_tira_o_que_a_ultima_versao_ignora() {
    let (pack, repo) = TestPack::versioned();
    // A negação da 0.9.0 não anula a regra da última versão.
    let mut rules = gitignore_without(&["/saves/"]);
    rules.extend_from_slice(b"!/saves/\n");
    pack.write(".gitignore", &rules);
    pack.write("config/a.toml", b"a = 0\n");
    save(&repo, "0.9.0", 1);
    pack.write(".gitignore", &gitignore_without(&["/saves/"]));
    pack.write("config/a.toml", b"a = 1\n");
    save(&repo, "1.0.0", 2);
    pack.write(".gitignore", gitignore_template().as_bytes());
    pack.write("config/a.toml", b"a = 2\n");
    save(&repo, "1.1.0", 3);
    pack.write("saves/Mundo/level.dat", b"mundo do dono");

    restore(&repo, "1.0.0", 4).unwrap();
    // Um arquivo novo que nenhuma regra cobre continua saindo.
    pack.write("config/novo.toml", b"novo = true\n");
    let second = restore(&repo, "0.9.0", 5).unwrap();
    let recovered = recover(&repo, &second.safety_point.name, 6);

    assert_eq!(second.deleted, ["config/novo.toml"]);
    assert!(recovered.deleted.is_empty(), "{:?}", recovered.deleted);
    assert_eq!(pack.read("saves/Mundo/level.dat"), b"mundo do dono");
    for report in [&second, &recovered] {
        let point = &report.safety_point.name;
        assert_eq!(kept(&repo, point, "saves/Mundo/level.dat"), None);
    }
    let blob = git2::Oid::hash_object(git2::ObjectType::Blob, b"mundo do dono").unwrap();
    assert!(
        !raw(&pack).odb().unwrap().exists(blob),
        "o mundo foi copiado para dentro do .git"
    );
}

/// versioning-4: o destino tem um arquivo no lugar de uma pasta com arquivos que ele ignora.
/// O que não foi guardado não sai: a volta falha e tudo fica como estava.
#[test]
fn arquivo_no_lugar_de_uma_pasta_com_ignorados_do_destino_desfaz_tudo() {
    let (pack, repo) = TestPack::versioned();
    pack.write("config/a.toml", b"a = 1\n");
    save(&repo, "1.0.0", 1);
    let mut rules = gitignore_template().into_bytes();
    rules.extend_from_slice(b"/dados/\n");
    pack.write(".gitignore", &rules);
    pack.write("config/a.toml", b"a = 2\n");
    pack.write("dados", b"agora e um arquivo\n");
    save(&repo, "1.1.0", 2);
    restore(&repo, "1.0.0", 3).unwrap();
    pack.write("dados/mundo.dat", b"mundo");
    let before = full_state(&pack, &repo);

    let error = restore(&repo, "1.1.0", 4).unwrap_err();

    assert!(matches!(error, Error::Core(_)), "{error}");
    assert_eq!(full_state(&pack, &repo), before);
}

/// versioning-4: um arquivo que o destino tem, mesmo coberto pelas regras dele, é guardado e
/// trocado como qualquer outro (CA-T17-01).
#[test]
fn arquivo_do_destino_coberto_pelas_regras_dele_e_guardado_e_trocado() {
    let (pack, repo) = TestPack::versioned();
    pack.write(".gitignore", &gitignore_without(&["*.bak"]));
    pack.write("config/a.bak", b"da 1.0.0\n");
    save(&repo, "1.0.0", 1);
    // A regra entra, mas o arquivo continua no histórico.
    pack.write(".gitignore", gitignore_template().as_bytes());
    pack.write("config/a.bak", b"da 1.1.0\n");
    save(&repo, "1.1.0", 2);
    let version_2 = pack.hashes();
    pack.remove("config/a.bak");
    save(&repo, "1.2.0", 3);
    restore(&repo, "1.0.0", 4).unwrap();
    pack.write("config/a.bak", b"editado\n");

    let report = restore(&repo, "1.1.0", 5).unwrap();

    assert_eq!(pack.hashes(), version_2);
    assert_eq!(
        kept(&repo, &report.safety_point.name, "config/a.bak").as_deref(),
        Some(b"editado\n".as_slice())
    );
}

/// A 1.0.0 tem `config/a.bak`; na 1.1.0 ele saiu do histórico e `*.bak` passou a ser ignorado.
/// Depois nasce outro `config/a.bak`, que só existe na pasta.
fn pack_with_ignored_in_the_way() -> (TestPack, PackRepo) {
    let (pack, repo) = TestPack::versioned();
    pack.write(".gitignore", &gitignore_without(&["*.bak"]));
    pack.write("config/a.bak", b"da 1.0.0\n");
    pack.write("config/z.toml", b"z = 1\n");
    save(&repo, "1.0.0", 1);
    pack.write(".gitignore", gitignore_template().as_bytes());
    pack.remove("config/a.bak");
    pack.write("config/z.toml", b"z = 2\n");
    save(&repo, "1.1.0", 2);
    pack.write("config/a.bak", b"so existe na pasta\n");
    (pack, repo)
}

/// versioning-3: o arquivo ignorado que ocupa um caminho do destino é guardado antes de ser
/// trocado, e recuperar o ponto de segurança o devolve.
#[test]
fn ignorado_no_caminho_do_destino_e_guardado_antes_de_ser_trocado() {
    let (pack, repo) = pack_with_ignored_in_the_way();
    let before = pack.hashes();

    let report = restore(&repo, "1.0.0", 3).unwrap();

    assert_eq!(pack.read("config/a.bak"), b"da 1.0.0\n");
    assert_eq!(
        kept(&repo, &report.safety_point.name, "config/a.bak").as_deref(),
        Some(b"so existe na pasta\n".as_slice())
    );
    recover(&repo, &report.safety_point.name, 4);
    assert_eq!(pack.hashes(), before);
}

/// versioning-3: se a volta falha e a reserva do arquivo ignorado não pode ser renomeada, ele é
/// regravado a partir do ponto de segurança.
#[test]
fn ignorado_no_caminho_do_destino_volta_quando_a_reserva_falha() {
    let (pack, repo) = pack_with_ignored_in_the_way();
    let before = full_state(&pack, &repo);
    // Gravações em ordem: `.gitignore`, `config/a.bak`, `config/z.toml` (a que falha). O
    // desfazer tira o `config/a.bak` novo e falha ao renomear a reserva dele.
    let _apply = fault::arm_after("versioning.restore.apply", 2);
    let _rollback = fault::arm_after("versioning.restore.rollback", 1);

    let error = restore(&repo, "1.0.0", 3).unwrap_err();

    assert!(matches!(error, Error::Core(_)), "{error}");
    assert_eq!(full_state(&pack, &repo), before);
}

/// Um caminho que só muda a caixa é o mesmo arquivo no Windows: não entra em dobro no ponto de
/// segurança.
#[test]
fn caminho_que_so_muda_a_caixa_nao_entra_em_dobro() {
    let (pack, repo) = TestPack::versioned();
    pack.write("config/a.toml", b"a = 1\n");
    save(&repo, "1.0.0", 1);
    let version_1 = pack.hashes();
    pack.remove("config/a.toml");
    save(&repo, "1.1.0", 2);
    pack.write("config/A.toml", b"a = 2\n");
    save(&repo, "1.2.0", 3);

    let report = restore(&repo, "1.0.0", 4).unwrap();

    let point = &report.safety_point.name;
    assert_eq!(kept(&repo, point, "config/a.toml"), None);
    assert_eq!(
        kept(&repo, point, "config/A.toml").as_deref(),
        Some(b"a = 2\n".as_slice())
    );
    assert_eq!(pack.hashes(), version_1);
}

/// No Linux, dois nomes que só mudam a caixa são arquivos diferentes: o ignorado é guardado.
#[cfg(target_os = "linux")]
#[test]
fn ignorado_com_vizinho_de_outra_caixa_tambem_e_guardado() {
    let (pack, repo) = TestPack::versioned();
    pack.write("config/a.toml", b"a = 1\n");
    save(&repo, "1.0.0", 1);
    let mut rules = gitignore_template().into_bytes();
    rules.extend_from_slice(b"/config/a.toml\n");
    pack.write(".gitignore", &rules);
    pack.remove("config/a.toml");
    pack.write("config/A.toml", b"a = 2\n");
    save(&repo, "1.1.0", 2);
    pack.write("config/a.toml", b"so existe na pasta\n");

    let report = restore(&repo, "1.0.0", 3).unwrap();

    assert_eq!(
        kept(&repo, &report.safety_point.name, "config/a.toml").as_deref(),
        Some(b"so existe na pasta\n".as_slice())
    );
}

const LEFTOVER: &str = ".warden-restore-1-0.warden-tmp";

/// versioning-7: a pasta de preparação que sobrou de uma volta interrompida nunca conta como
/// arquivo do pack, mesmo sem a regra no `.gitignore`, e a próxima volta que der certo a apaga.
#[test]
fn sobra_de_uma_volta_interrompida_nao_e_do_pack_e_sai_na_proxima() {
    let (pack, repo) = TestPack::versioned();
    pack.write(".gitignore", &gitignore_without(&["*.warden-tmp"]));
    pack.write("config/a.toml", b"a = 1\n");
    save(&repo, "1.0.0", 1);
    let version_1 = pack.hashes();
    let reserve = format!("{LEFTOVER}/0");
    pack.write(&reserve, b"reserva");

    // Pelo repositório recém-criado e por um aberto depois.
    let reopened = PackRepo::open(&pack.root).unwrap();
    for repo in [&repo, &reopened] {
        assert_eq!(repo.unsaved_changes().unwrap(), []);
        pack.write("config/a.toml", b"a = 2\n");
        let files = repo.files_at(&Snapshot::WorkingTree).unwrap();
        assert!(!files.contains(&reserve), "{files:?}");
        pack.write("config/a.toml", b"a = 1\n");
    }
    pack.write("config/a.toml", b"a = 2\n");
    save(&reopened, "1.1.0", 2);
    let saved = repo.files_at(&Snapshot::Version("1.1.0".into())).unwrap();
    assert!(!saved.contains(&reserve), "{saved:?}");

    // Uma volta que falha não a apaga: ela pode guardar reservas.
    {
        let _guard = fault::arm("versioning.restore.apply");
        restore(&repo, "1.0.0", 3).unwrap_err();
    }
    assert!(pack.exists(&reserve));
    let report = restore(&repo, "1.0.0", 4).unwrap();
    assert!(report.leftover_temp_files.is_empty());
    assert_eq!(pack.hashes(), version_1);
    assert!(!pack.exists(LEFTOVER));
}

/// versioning-7: se uma versão antiga foi salva com a sobra dentro, voltar para ela continua
/// devolvendo a árvore exata (CA-T17-01).
#[test]
fn sobra_que_faz_parte_da_versao_de_destino_fica() {
    let (pack, repo) = TestPack::versioned();
    pack.write(".gitignore", &gitignore_without(&["*.warden-tmp"]));
    let reserve = format!("{LEFTOVER}/0");
    pack.write(&reserve, b"reserva");
    let git = raw(&pack);
    let mut index = git.index().unwrap();
    index.add_path(std::path::Path::new(&reserve)).unwrap();
    index.write().unwrap();
    save(&repo, "1.0.0", 1);
    let version_1 = pack.hashes();
    fs::remove_dir_all(pack.path(LEFTOVER)).unwrap();
    save(&repo, "1.1.0", 2);

    restore(&repo, "1.0.0", 3).unwrap();

    assert_eq!(pack.hashes(), version_1);
}

/// versioning-5: voltar entre duas versões em que só a caixa do nome mudou, com o repositório
/// como o git o deixa no Windows.
#[test]
fn voltar_entre_versoes_que_so_mudam_a_caixa_do_nome() {
    let (pack, _) = TestPack::versioned();
    raw(&pack)
        .config()
        .unwrap()
        .set_bool("core.ignorecase", true)
        .unwrap();
    let repo = PackRepo::open(&pack.root).unwrap();
    pack.write("config/Create.toml", b"a = 1\n");
    save(&repo, "1.0.0", 1);
    let version_1 = pack.hashes();
    fs::rename(
        pack.path("config/Create.toml"),
        pack.path("config/create.toml"),
    )
    .unwrap();
    save(&repo, "1.1.0", 2);
    let version_2 = pack.hashes();
    assert_ne!(version_1, version_2);

    let report = restore(&repo, "1.0.0", 3).unwrap();
    assert_eq!(pack.hashes(), version_1);
    let point = repo
        .files_at(&Snapshot::SafetyPoint(report.safety_point.name.clone()))
        .unwrap();
    assert!(
        point.contains(&"config/create.toml".to_owned()),
        "{point:?}"
    );
    assert!(
        !point.contains(&"config/Create.toml".to_owned()),
        "{point:?}"
    );

    recover(&repo, &report.safety_point.name, 4);
    assert_eq!(pack.hashes(), version_2);
    assert!(repo.unsaved_changes().unwrap().is_empty());
}

/// pa-30: a 1.0.0 é de antes da regra `/saves/`. Depois de voltar para ela, os mundos aparecem
/// sem regra que os cubra, mas não entram nas alterações nem na próxima versão salva.
#[test]
fn salvar_depois_de_voltar_nao_leva_os_mundos() {
    let (pack, repo) = TestPack::versioned();
    let old_rules = gitignore_without(&["/saves/", "/screenshots/", "/logs/", "/crash-reports/"]);
    pack.write(".gitignore", &old_rules);
    pack.write("config/a.toml", b"a = 1\n");
    save(&repo, "1.0.0", 1);
    pack.write(".gitignore", gitignore_template().as_bytes());
    pack.write("config/a.toml", b"a = 2\n");
    save(&repo, "1.1.0", 2);
    let game_data = [
        ("saves/Mundo/level.dat", "mundo do dono"),
        ("screenshots/2026-10-01.png", "captura do dono"),
        ("logs/latest.txt", "registro do jogo"),
        ("crash-reports/erro.txt", "relatorio do jogo"),
    ];
    for (path, content) in game_data {
        pack.write(path, content.as_bytes());
    }

    restore(&repo, "1.0.0", 3).unwrap();
    let pending: Vec<String> = repo
        .unsaved_changes()
        .unwrap()
        .into_iter()
        .map(|change| change.path)
        .collect();
    assert_eq!(pending, [".gitignore", "config/a.toml"]);
    save(&repo, "1.2.0", 4);

    let saved = repo
        .files_at(&Snapshot::Version("1.2.0".to_owned()))
        .unwrap();
    let odb_repo = raw(&pack);
    let odb = odb_repo.odb().unwrap();
    for (path, content) in game_data {
        assert!(!saved.contains(&path.to_owned()), "{saved:?}");
        let blob = git2::Oid::hash_object(git2::ObjectType::Blob, content.as_bytes()).unwrap();
        assert!(!odb.exists(blob), "{path} foi copiado para dentro do .git");
        assert_eq!(pack.read(path), content.as_bytes());
    }
    assert!(repo.unsaved_changes().unwrap().is_empty());
}

/// Duas versões em que só a caixa do nome de duas pastas mudou (`Config/mod` e `config/Mod`),
/// com o repositório como o git o deixa no Windows e um arquivo ignorado dentro delas.
fn pack_with_renamed_folder() -> (TestPack, PackRepo) {
    let (pack, _) = TestPack::versioned();
    raw(&pack)
        .config()
        .unwrap()
        .set_bool("core.ignorecase", true)
        .unwrap();
    let repo = PackRepo::open(&pack.root).unwrap();
    pack.write("Config/mod/a.toml", b"a = 1\n");
    pack.write("Config/b.toml", b"b = 1\n");
    save(&repo, "1.0.0", 1);
    // No Windows, trocar só a caixa de uma pasta é um renome; no Linux também.
    fs::rename(pack.path("Config/mod"), pack.path("Config/Mod")).unwrap();
    fs::rename(pack.path("Config"), pack.path("config")).unwrap();
    save(&repo, "1.1.0", 2);
    pack.write("config/Mod/notas.bak", b"minhas notas");
    (pack, repo)
}

/// pb-63: voltar a uma versão em que só mudou a caixa do nome de uma pasta muda o nome no disco.
/// O que o `.gitignore` exclui vai junto, porque é a mesma pasta.
#[test]
fn voltar_troca_a_caixa_do_nome_de_pastas() {
    let (pack, repo) = pack_with_renamed_folder();
    let before = full_state(&pack, &repo);

    let report = restore(&repo, "1.0.0", 3).unwrap();

    assert_eq!(pack.dirs(), ["Config", "Config/mod"]);
    assert_eq!(pack.read("Config/mod/a.toml"), b"a = 1\n");
    assert_eq!(pack.read("Config/b.toml"), b"b = 1\n");
    assert_eq!(pack.read("Config/mod/notas.bak"), b"minhas notas");
    recover(&repo, &report.safety_point.name, 4);
    assert_eq!(pack.dirs(), before.1);
    assert_eq!(pack.hashes(), before.0);
}

/// pb-63: o Warden encerrado entre as duas renomeações deixa a pasta com o nome provisório, que o
/// git ignora. Voltar de versão devolve o nome antes de tudo, com o que o `.gitignore` exclui
/// dentro.
#[test]
fn voltar_devolve_o_nome_da_pasta_que_ficou_com_o_provisorio() {
    let (pack, repo) = pack_with_renamed_folder();
    // Como fica o disco se o Warden morre no meio da troca de `config` para `Config`.
    let leftover = ".warden-case-999999-0.config.warden-tmp";
    fs::rename(pack.path("config"), pack.path(leftover)).unwrap();

    restore(&repo, "1.0.0", 3).unwrap();

    assert_eq!(pack.dirs(), ["Config", "Config/mod"]);
    assert_eq!(pack.read("Config/mod/notas.bak"), b"minhas notas");
}

/// pb-63: se algo falha no meio, os nomes das pastas voltam a ser os de antes.
#[test]
fn falha_na_troca_de_caixa_de_uma_pasta_desfaz_tudo() {
    let (probe_pack, probe_repo) = pack_with_renamed_folder();
    let case_probe = fault::arm_after("versioning.restore.case", usize::MAX);
    let apply_probe = fault::arm_after("versioning.restore.apply", usize::MAX);
    restore(&probe_repo, "1.0.0", 3).unwrap();
    let case_steps = fault::hits("versioning.restore.case");
    let apply_steps = fault::hits("versioning.restore.apply");
    drop((case_probe, apply_probe, probe_pack));
    // Duas pastas, cada uma em dois passos.
    assert_eq!(case_steps, 4);

    let (pack, repo) = pack_with_renamed_folder();
    let before = full_state(&pack, &repo);
    for (point, steps) in [
        ("versioning.restore.case", case_steps),
        ("versioning.restore.apply", apply_steps),
    ] {
        for step in 0..steps {
            let _guard = fault::arm_after(point, step);
            let error = restore(&repo, "1.0.0", 3).unwrap_err();
            assert!(matches!(error, Error::Core(_)), "{point} {step}: {error}");
            assert_eq!(full_state(&pack, &repo), before, "{point} {step}");
        }
    }
    restore(&repo, "1.0.0", 4).unwrap();
    assert_eq!(pack.dirs(), ["Config", "Config/mod"]);
}
