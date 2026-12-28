//! Salvar versão, validar o número e marcar versão final (SPEC T16 e T17; CA-T16-03 a CA-T16-05
//! no nível da crate).

#![allow(linker_messages)]
// libgit2 no MSVC exporta símbolos; veja o relatório da V-01
// Auxiliares fora de `#[test]`: falhar com pânico reprova o teste que chamou.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{TestPack, at, git_status, identity, raw};
use warden_core::DomainError as _;
use warden_versioning::{
    Error, FINAL_REF_PREFIX, InitialPoint, PUBLISH_TAG_PREFIX, PackRepo, SaveVersion, SavedVersion,
    Snapshot,
};

fn save(repo: &PackRepo, version: &str, minutes: i64) -> Result<SavedVersion, Error> {
    repo.save_version(&SaveVersion {
        version,
        tag_message: &format!("## {version} — 2026-10-01\n\n- mudança\n"),
        identity: &identity(),
        when: at(minutes),
        mark_final: false,
    })
}

#[test]
fn ca_t16_03_salvar_grava_commit_e_tag_anotada_e_deixa_tudo_limpo() {
    let (pack, repo) = TestPack::versioned();
    pack.write_pack_toml("1.3.0", "1.21.1", &[("fabric", "0.16.9")]);
    pack.write(
        "CHANGELOG.md",
        "# Changelog\n\n## 1.3.0 — 2026-10-01\n".as_bytes(),
    );
    pack.write("config/ação.toml", "x = 1\n".as_bytes());

    let saved = repo
        .save_version(&SaveVersion {
            version: "1.3.0",
            tag_message: "## 1.3.0 — 2026-10-01\n\n### Configs alteradas\n- config/ação.toml\n",
            identity: &identity(),
            when: at(10),
            mark_final: false,
        })
        .unwrap();

    assert_eq!(saved.version, "1.3.0");
    assert_eq!(saved.date, "2026-10-01T12:10:00-03:00");
    assert!(!saved.is_final && !saved.is_published && saved.reachable);
    assert!(repo.unsaved_changes().unwrap().is_empty());
    assert!(git_status(&pack).is_empty(), "{:?}", git_status(&pack));

    let git = raw(&pack);
    let head = git.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.id().to_string(), saved.commit);
    assert_eq!(head.message().unwrap(), "Versão 1.3.0");
    assert_eq!(head.parent_count(), 1);
    let tag = git
        .find_reference("refs/tags/v1.3.0")
        .unwrap()
        .peel_to_tag()
        .unwrap();
    assert_eq!(tag.target_id(), head.id());
    assert_eq!(
        tag.message().unwrap().unwrap(),
        "## 1.3.0 — 2026-10-01\n\n### Configs alteradas\n- config/ação.toml\n"
    );
    assert_eq!(tag.tagger().unwrap().name().unwrap(), "Autor de Teste");
    // A árvore salva tem o pack.toml com a versão nova.
    let blob = head
        .tree()
        .unwrap()
        .get_path(std::path::Path::new("pack.toml"))
        .unwrap()
        .to_object(&git)
        .unwrap()
        .peel_to_blob()
        .unwrap();
    assert!(String::from_utf8_lossy(blob.content()).contains("version = \"1.3.0\""));

    let versions = repo.versions().unwrap();
    assert_eq!(versions, vec![SavedVersion { ..saved }]);
    assert_eq!(repo.last_version().unwrap().unwrap().to_string(), "1.3.0");
}

#[test]
fn ca_t16_04_versao_menor_que_a_ultima_e_recusada_com_explicacao() {
    let (pack, repo) = TestPack::versioned();
    pack.write("config/a.toml", b"a = 1\n");
    save(&repo, "1.2.0", 1).unwrap();
    pack.write("config/a.toml", b"a = 2\n");

    let error = save(&repo, "1.0.0", 2).unwrap_err();
    assert!(matches!(error, Error::VersionNotGreater { .. }), "{error}");
    let params = error.params();
    assert_eq!(params["version"], "1.0.0");
    assert_eq!(params["last"], "1.2.0");

    let same = save(&repo, "1.2.0", 2).unwrap_err();
    assert!(matches!(same, Error::VersionExists { .. }), "{same}");
    // Pré-versão de 1.2.0 é menor que 1.2.0.
    assert!(matches!(
        save(&repo, "1.2.0-beta.1", 2).unwrap_err(),
        Error::VersionNotGreater { .. }
    ));
    // Nada foi gravado nas tentativas recusadas.
    assert_eq!(repo.unsaved_changes().unwrap().len(), 1);
    assert_eq!(repo.versions().unwrap().len(), 1);
    save(&repo, "1.2.1", 3).unwrap();
}

#[test]
fn numero_invalido_e_recusado() {
    let (pack, repo) = TestPack::versioned();
    pack.write("config/a.toml", b"a = 1\n");
    for text in ["", "1.0", "v1.0.0", "1.0.0.0", "01.0.0", "um"] {
        let error = save(&repo, text, 1).unwrap_err();
        assert!(
            matches!(error, Error::InvalidVersion { .. }),
            "{text:?}: {error}"
        );
        assert_eq!(error.params()["version"], text);
    }
    assert!(repo.validate_new_version("2.0.0-rc.1").is_ok());
}

#[test]
fn nada_mudou_desde_a_ultima_versao() {
    let (pack, repo) = TestPack::versioned();
    let error = save(&repo, "0.1.0", 1).unwrap_err();
    assert!(
        matches!(error, Error::NothingChanged { last: None }),
        "{error}"
    );
    pack.write("config/a.toml", b"a = 1\n");
    save(&repo, "0.1.0", 1).unwrap();
    let error = save(&repo, "0.2.0", 2).unwrap_err();
    assert!(
        matches!(&error, Error::NothingChanged { last: Some(last) } if last == "0.1.0"),
        "{error}"
    );
    assert_eq!(error.params()["last"], "0.1.0");
}

#[test]
fn salvar_inclui_arquivos_apagados_e_novos() {
    let (pack, repo) = TestPack::versioned();
    pack.write("config/velho.toml", b"v = 1\n");
    save(&repo, "0.1.0", 1).unwrap();
    pack.remove("config/velho.toml");
    pack.write("config/novo/opções.json", "{}\n".as_bytes());
    save(&repo, "0.2.0", 2).unwrap();
    let git = raw(&pack);
    let tree = git.head().unwrap().peel_to_tree().unwrap();
    assert!(
        tree.get_path(std::path::Path::new("config/velho.toml"))
            .is_err()
    );
    assert!(
        tree.get_path(std::path::Path::new("config/novo/opções.json"))
            .is_ok()
    );
    assert!(git_status(&pack).is_empty());
}

#[test]
fn ca_t16_05_versao_final_marca_desmarca_sem_tocar_nos_arquivos() {
    let (pack, repo) = TestPack::versioned();
    pack.write("config/a.toml", b"a = 1\n");
    let saved = repo
        .save_version(&SaveVersion {
            version: "1.0.0",
            tag_message: "final",
            identity: &identity(),
            when: at(1),
            mark_final: true,
        })
        .unwrap();
    assert!(saved.is_final);
    let git = raw(&pack);
    let final_ref = git
        .find_reference(&format!("{FINAL_REF_PREFIX}v1.0.0"))
        .unwrap();
    assert_eq!(final_ref.target().unwrap().to_string(), saved.commit);
    let before = pack.hashes();
    let head_before = repo.head_id().unwrap();

    repo.set_final("1.0.0", false).unwrap();
    assert!(!repo.versions().unwrap()[0].is_final);
    // Desmarcar de novo não é erro.
    repo.set_final("1.0.0", false).unwrap();
    repo.set_final("1.0.0", true).unwrap();
    assert!(repo.versions().unwrap()[0].is_final);

    assert_eq!(pack.hashes(), before);
    assert_eq!(repo.head_id().unwrap(), head_before);
    assert!(repo.unsaved_changes().unwrap().is_empty());
    // Nenhum remoto foi configurado: nada vai para o GitHub ao salvar ou marcar.
    assert_eq!(git.remotes().unwrap().len(), 0);
}

#[test]
fn falha_ao_marcar_como_final_nao_desfaz_a_versao_salva() {
    let (pack, repo) = TestPack::versioned();
    pack.write("config/a.toml", b"a = 1\n");
    // Um arquivo no lugar da pasta impede a gravação da marca.
    let blocker = pack.path(&format!(".git/{}", FINAL_REF_PREFIX.trim_end_matches('/')));
    std::fs::create_dir_all(blocker.parent().unwrap()).unwrap();
    std::fs::write(&blocker, b"").unwrap();

    let saved = repo
        .save_version(&SaveVersion {
            version: "1.0.0",
            tag_message: "final",
            identity: &identity(),
            when: at(1),
            mark_final: true,
        })
        .unwrap();
    assert!(!saved.is_final, "o resultado diz que a marca não foi feita");
    assert!(raw(&pack).find_reference("refs/tags/v1.0.0").is_ok());
    assert!(repo.unsaved_changes().unwrap().is_empty());

    std::fs::remove_file(&blocker).unwrap();
    assert_eq!(repo.versions().unwrap(), vec![saved]);
    repo.set_final("1.0.0", true).unwrap();
    assert!(repo.versions().unwrap()[0].is_final);
}

#[test]
fn versao_publicada_nao_pode_ser_desmarcada() {
    let (pack, repo) = TestPack::versioned();
    pack.write("config/a.toml", b"a = 1\n");
    let saved = save(&repo, "1.0.0", 1).unwrap();
    repo.set_final("1.0.0", true).unwrap();
    let git = raw(&pack);
    git.reference(
        &format!("{PUBLISH_TAG_PREFIX}v1.0.0"),
        git2::Oid::from_str(&saved.commit).unwrap(),
        false,
        "teste: publicada",
    )
    .unwrap();
    assert!(repo.versions().unwrap()[0].is_published);
    let error = repo.set_final("1.0.0", false).unwrap_err();
    assert!(matches!(error, Error::VersionPublished { .. }), "{error}");
    assert!(repo.versions().unwrap()[0].is_final);
}

#[test]
fn marcar_versao_inexistente() {
    let (_pack, repo) = TestPack::versioned();
    assert!(matches!(
        repo.set_final("9.9.9", true).unwrap_err(),
        Error::VersionNotFound { .. }
    ));
    assert!(matches!(
        repo.set_final("x", true).unwrap_err(),
        Error::InvalidVersion { .. }
    ));
}

#[test]
fn falha_ao_gravar_a_tag_devolve_a_branch() {
    let (pack, repo) = TestPack::versioned();
    let initial = repo.head_id().unwrap();
    pack.write("config/a.toml", b"a = 1\n");
    // Uma referência `v1.0.0/x` impede a referência `v1.0.0` (nome em conflito): a gravação
    // da tag falha depois do commit.
    let git = raw(&pack);
    let head = git.head().unwrap().target().unwrap();
    git.reference("refs/tags/v1.0.0/x", head, false, "teste: bloqueio")
        .unwrap();
    let error = save(&repo, "1.0.0", 1).unwrap_err();
    assert!(
        matches!(error, Error::Git { .. } | Error::VersionExists { .. }),
        "{error}"
    );
    assert_eq!(repo.head_id().unwrap(), initial);
    assert_eq!(repo.unsaved_changes().unwrap().len(), 1);
}

#[test]
fn versoes_em_ordem_da_maior_para_a_menor() {
    let (pack, repo) = TestPack::versioned();
    for (i, version) in ["0.1.0", "0.2.0", "0.10.0", "1.0.0-beta.1", "1.0.0"]
        .into_iter()
        .enumerate()
    {
        pack.write("config/a.toml", format!("a = {i}\n").as_bytes());
        save(&repo, version, i64::try_from(i).unwrap() + 1).unwrap();
    }
    let versions: Vec<String> = repo
        .versions()
        .unwrap()
        .into_iter()
        .map(|saved| saved.version)
        .collect();
    assert_eq!(
        versions,
        ["1.0.0", "1.0.0-beta.1", "0.10.0", "0.2.0", "0.1.0"]
    );
}

#[test]
fn arvore_de_uma_versao_salva_para_a_exportacao() {
    use warden_versioning::Snapshot;
    let (pack, repo) = TestPack::versioned();
    pack.write("config/ação.toml", b"a = 1\r\n");
    save(&repo, "1.0.0", 1).unwrap();
    pack.write("config/ação.toml", b"a = 2\n");
    pack.write("config/novo.toml", b"novo\n");
    pack.write("logs/latest.log", b"ignorado");

    let v1 = Snapshot::Version("1.0.0".into());
    let files = repo.files_at(&v1).unwrap();
    assert_eq!(
        files,
        [
            ".gitattributes",
            ".gitignore",
            "config/ação.toml",
            "index.toml",
            "pack.toml"
        ]
    );
    assert_eq!(
        repo.read_file_at(&v1, "config/ação.toml").unwrap().unwrap(),
        b"a = 1\r\n"
    );
    assert_eq!(repo.read_file_at(&v1, "config/novo.toml").unwrap(), None);
    assert_eq!(repo.read_file_at(&v1, "config").unwrap(), None);
    assert!(
        repo.read_file_at(&Snapshot::WorkingTree, "pack.toml")
            .is_err()
    );
    assert_eq!(
        repo.read_file_at(&Snapshot::Empty, "pack.toml").unwrap(),
        None
    );
    assert!(repo.files_at(&Snapshot::Empty).unwrap().is_empty());
    let now = repo.files_at(&Snapshot::WorkingTree).unwrap();
    assert!(now.contains(&"config/novo.toml".to_owned()));
    assert!(!now.contains(&"logs/latest.log".to_owned()));
    assert!(matches!(
        repo.files_at(&Snapshot::Version("3.0.0".into()))
            .unwrap_err(),
        Error::VersionNotFound { .. }
    ));
}

/// O que o Histórico devolve pelas versões salvas, comparado com o disco de agora.
#[test]
fn caminhos_guardados_em_alguma_versao() {
    let (pack, repo) = TestPack::versioned();
    pack.write("mods/igual.jar", b"igual");
    pack.write("mods/mudado.jar", b"antes");
    pack.write("mods/antigo.jar", b"primeira");
    pack.write("mods/apagado.jar", b"apagado");
    pack.write("config/linhas.txt", b"a\r\nb\r\n");
    save(&repo, "1.0.0", 1).unwrap();
    pack.write("mods/antigo.jar", b"segunda");
    save(&repo, "1.1.0", 2).unwrap();
    // Depois da última versão.
    pack.write("mods/mudado.jar", b"depois");
    pack.write("mods/antigo.jar", b"primeira");
    pack.remove("mods/apagado.jar");
    pack.write("mods/novo.jar", b"novo");
    // Num commit feito por fora, sem versão: o Histórico não o mostra.
    pack.write("mods/so-no-head.jar", b"head");
    commit_without_version(&pack, "mods/so-no-head.jar");

    let paths: Vec<String> = [
        "mods/igual.jar",
        "mods/mudado.jar",
        "mods/antigo.jar",
        "mods/apagado.jar",
        "config/linhas.txt",
        "mods/novo.jar",
        "mods/so-no-head.jar",
        "mods/nunca-existiu.jar",
        // Uma pasta não é um arquivo guardado.
        "mods",
    ]
    .map(ToOwned::to_owned)
    .to_vec();
    let kept: Vec<String> = repo.kept_in_versions(&paths).unwrap().into_iter().collect();
    assert_eq!(
        kept,
        [
            "config/linhas.txt",
            "mods/antigo.jar",
            "mods/apagado.jar",
            "mods/igual.jar",
        ]
    );
    assert!(repo.kept_in_versions(&[]).unwrap().is_empty());
}

fn commit_without_version(pack: &TestPack, path: &str) {
    let git = raw(pack);
    let mut index = git.index().unwrap();
    index.add_path(std::path::Path::new(path)).unwrap();
    let tree = git.find_tree(index.write_tree().unwrap()).unwrap();
    let head = git.head().unwrap().peel_to_commit().unwrap();
    let who = git2::Signature::now("Outro", "outro@example.com").unwrap();
    git.commit(Some("HEAD"), &who, &who, "por fora", &tree, &[&head])
        .unwrap();
}

/// Quem usa a crate monta um `ChangeSet` a partir do padrão: nenhum campo pode ser só dela, senão
/// a sintaxe `..ChangeSet::default()` deixa de compilar fora (E0451).
#[test]
fn o_change_set_se_monta_por_fora_da_crate() {
    let changes = warden_versioning::ChangeSet {
        configs: vec!["config/a.toml".into()],
        ..warden_versioning::ChangeSet::default()
    };
    assert_eq!(changes.configs, ["config/a.toml"]);
}

/// O `.gitignore` do Warden sem as regras dos dados do jogo, como o de um pack importado.
fn rules_without_game_data() -> String {
    warden_packwiz::hygiene::gitignore_template()
        .lines()
        .filter(|line| !["/saves/", "/screenshots/", "/logs/", "/crash-reports/"].contains(line))
        .flat_map(|line| [line, "\n"])
        .collect()
}

fn version_files(repo: &PackRepo, version: &str) -> Vec<String> {
    repo.files_at(&Snapshot::Version(version.to_owned()))
        .unwrap()
}

fn blob_exists(pack: &TestPack, content: &[u8]) -> bool {
    let id = git2::Oid::hash_object(git2::ObjectType::Blob, content).unwrap();
    raw(pack).odb().unwrap().exists(id)
}

/// pa-30: o mundo que o pack distribui (está no `index.toml`) e o que o `.gitignore` libera com
/// `!` entram; o resto das pastas do jogo, não.
#[test]
fn mundo_distribuido_ou_liberado_entra_na_versao() {
    let (pack, repo) = TestPack::versioned();
    let mut rules = rules_without_game_data();
    // Uma negação genérica não é sobre as pastas do jogo.
    rules.push_str("!/saves/Liberado/\n!*.dat\n");
    pack.write(".gitignore", rules.as_bytes());
    pack.write(
        "index.toml",
        b"hash-format = \"sha256\"\n\n[[files]]\nfile = \"saves/Exemplo/level.dat\"\nhash = \"0\"\n",
    );
    pack.write("saves/Exemplo/level.dat", b"mundo do pack");
    pack.write("saves/Liberado/level.dat", b"mundo liberado");
    pack.write("saves/Teste/level.dat", b"mundo de teste");

    save(&repo, "1.0.0", 1).unwrap();

    let files = version_files(&repo, "1.0.0");
    assert!(
        files.contains(&"saves/Exemplo/level.dat".to_owned()),
        "{files:?}"
    );
    assert!(
        files.contains(&"saves/Liberado/level.dat".to_owned()),
        "{files:?}"
    );
    assert!(
        !files.contains(&"saves/Teste/level.dat".to_owned()),
        "{files:?}"
    );
    assert!(!blob_exists(&pack, b"mundo de teste"));
    assert!(repo.unsaved_changes().unwrap().is_empty());
}

/// pa-30: o que o `refresh` pode deixar no índice. Fica o que o índice já distribuía (com a pasta
/// do mundo, menos o que o git ignora) e o que o `.gitignore` libera; o resto das pastas do jogo
/// sai.
#[test]
fn refresh_so_deixa_no_indice_o_que_o_pack_distribui() {
    let (pack, _repo) = TestPack::versioned();
    let mut rules = rules_without_game_data();
    // A exclusão depois do `!` volta a valer: o git não guarda o que está em `Travado`.
    rules.push_str("!/saves/Liberado/\n!/saves/Travado/\n/saves/Travado/*\nsaves/Exemplo/*.tmp\n");
    pack.write(".gitignore", rules.as_bytes());
    let before = [
        "config/a.toml",
        "saves/Exemplo/level.dat",
        "screenshots/capa.png",
    ]
    .map(String::from);
    let new = [
        "config/b.toml",
        "logs/latest.log",
        "saves/Exemplo/data/novo.dat",
        "saves/Exemplo/sobra.tmp",
        "saves/Liberado/level.dat",
        "saves/Teste/level.dat",
        "saves/Travado/level.dat",
        "screenshots/foto.png",
    ]
    .map(String::from);
    let after: Vec<String> = before.iter().chain(&new).cloned().collect();

    let out = warden_versioning::unlisted_game_data(&pack.root, &before, &after).unwrap();

    assert_eq!(
        out.into_iter().collect::<Vec<_>>(),
        [
            "logs/latest.log",
            "saves/Exemplo/sobra.tmp",
            "saves/Teste/level.dat",
            "saves/Travado/level.dat",
            "screenshots/foto.png",
        ]
    );

    // O git só reinclui um mundo se a pasta for excluída pelo conteúdo, e não inteira.
    let mut rules = rules_without_game_data();
    rules.push_str("/saves/*\n!/saves/Aberto/\n");
    pack.write(".gitignore", rules.as_bytes());
    let new = ["saves/Aberto/level.dat", "saves/Teste/level.dat"].map(String::from);
    let out = warden_versioning::unlisted_game_data(&pack.root, &[], &new).unwrap();
    assert_eq!(
        out.into_iter().collect::<Vec<_>>(),
        ["saves/Teste/level.dat"]
    );
}

/// pa-30: o ponto inicial de um pack importado sem as regras também não leva os mundos.
#[test]
fn ponto_inicial_de_pack_importado_nao_leva_os_mundos() {
    let pack = TestPack::new();
    pack.write(".gitignore", rules_without_game_data().as_bytes());
    pack.write("saves/Mundo/level.dat", b"mundo do dono");

    let repo = PackRepo::init(&pack.root, InitialPoint::Imported, &identity(), at(0)).unwrap();

    let files = repo.files_at(&Snapshot::WorkingTree).unwrap();
    assert!(
        !files.iter().any(|path| path.starts_with("saves/")),
        "{files:?}"
    );
    assert!(!blob_exists(&pack, b"mundo do dono"));
    assert!(repo.unsaved_changes().unwrap().is_empty());
}

/// pa-30: o que já está no histórico continua sendo salvo como está.
#[test]
fn arquivo_de_pasta_do_jogo_ja_no_historico_continua_sendo_salvo() {
    let (pack, repo) = TestPack::versioned();
    pack.write(".gitignore", rules_without_game_data().as_bytes());
    pack.write("saves/Antigo/level.dat", b"1");
    commit_without_version(&pack, "saves/Antigo/level.dat");
    pack.write("saves/Antigo/level.dat", b"22");

    let pending = repo.unsaved_changes().unwrap();
    assert!(
        pending
            .iter()
            .any(|change| change.path == "saves/Antigo/level.dat"),
        "{pending:?}"
    );
    save(&repo, "1.0.0", 1).unwrap();

    assert_eq!(
        repo.read_file_at(
            &Snapshot::Version("1.0.0".to_owned()),
            "saves/Antigo/level.dat"
        )
        .unwrap()
        .as_deref(),
        Some(b"22".as_slice())
    );
    assert!(repo.unsaved_changes().unwrap().is_empty());
}

/// pa-30: o que o `index.toml` do último commit lista continua do pack, no índice e no
/// histórico, mesmo que o índice de agora já não liste (o mundo saiu da pasta e voltou).
#[test]
fn o_indice_do_ultimo_commit_ainda_distribui_o_mundo_que_voltou() {
    let (pack, repo) = TestPack::versioned();
    pack.write(".gitignore", rules_without_game_data().as_bytes());
    pack.write(
        "index.toml",
        b"hash-format = \"sha256\"\n\n[[files]]\nfile = \"saves/Exemplo/level.dat\"\nhash = \"0\"\n",
    );
    pack.write("saves/Exemplo/level.dat", b"mundo do pack");
    save(&repo, "1.0.0", 1).unwrap();
    // O índice de uma ação feita com o mundo fora da pasta.
    pack.write("index.toml", b"hash-format = \"sha256\"\n");
    pack.write("saves/Exemplo/data/novo.dat", b"novo");
    pack.write("saves/Teste/level.dat", b"teste");

    let after = [
        "saves/Exemplo/data/novo.dat",
        "saves/Exemplo/level.dat",
        "saves/Teste/level.dat",
    ]
    .map(String::from);
    let out = warden_versioning::unlisted_game_data(&pack.root, &[], &after).unwrap();

    assert_eq!(
        out.into_iter().collect::<Vec<_>>(),
        ["saves/Teste/level.dat"]
    );
    let pending: Vec<String> = repo
        .unsaved_changes()
        .unwrap()
        .into_iter()
        .map(|change| change.path)
        .filter(|path| path.starts_with("saves/"))
        .collect();
    assert_eq!(pending, ["saves/Exemplo/data/novo.dat"]);
}

/// pa-30: um mundo posto no índice por fora (`git add`) não aparece na lista e não entra: o
/// índice não muda o resultado.
#[test]
fn mundo_posto_no_indice_por_fora_nao_entra_na_versao() {
    let (pack, repo) = TestPack::versioned();
    pack.write(".gitignore", rules_without_game_data().as_bytes());
    pack.write("saves/Mundo/level.dat", b"mundo do dono");
    let git = raw(&pack);
    let mut index = git.index().unwrap();
    index
        .add_path(std::path::Path::new("saves/Mundo/level.dat"))
        .unwrap();
    index.write().unwrap();

    let pending = repo.unsaved_changes().unwrap();
    assert!(
        !pending
            .iter()
            .any(|change| change.path.starts_with("saves/")),
        "{pending:?}"
    );
    save(&repo, "1.0.0", 1).unwrap();

    let files = version_files(&repo, "1.0.0");
    assert!(
        !files.iter().any(|path| path.starts_with("saves/")),
        "{files:?}"
    );
    assert!(repo.unsaved_changes().unwrap().is_empty());
}

/// pa-30: onde o git compara sem olhar a caixa (Windows), `Saves/` também é a pasta dos mundos,
/// como para o `.gitignore`.
#[test]
fn caixa_do_nome_da_pasta_segue_o_core_ignorecase() {
    let (pack, repo) = TestPack::versioned();
    drop(repo);
    raw(&pack)
        .config()
        .unwrap()
        .set_bool("core.ignorecase", true)
        .unwrap();
    let repo = PackRepo::open(&pack.root).unwrap();
    pack.write(".gitignore", rules_without_game_data().as_bytes());
    pack.write("Saves/Mundo/level.dat", b"mundo do dono");

    let pending = repo.unsaved_changes().unwrap();

    assert_eq!(pending.len(), 1, "{pending:?}");
    assert_eq!(pending[0].path, ".gitignore");
}
