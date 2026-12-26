//! "O que mudou durante o teste" com instâncias sintéticas (ROADMAP C-03; SPEC T15).
//!
//! Cada teste copia um pack para a instância com a materialização de verdade, tira a linha de
//! base, muda arquivos como o jogo mudaria (com a data de modificação adiantada, como depois de
//! uma sessão de jogo) e confere a captura, o que vai para o pack e se a próxima cópia do pack
//! passa sem pedir revisão.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines
)]

mod conformance_support;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use conformance_support::{TestPack, dirs, materialize_ok, sources, temp_dir};
use warden_instance::{
    CaptureApplyRequest, CaptureChange, CaptureDecision, CaptureError, CaptureGroup,
    CaptureResolution, CaptureStatus, InstanceDirs, Manifest, MaterializeOptions, OnModified,
    Outcome, PersonalConfigs, capture_after_exit, capture_after_exit_with, capture_texts,
    capture_view, discard, finish_apply, load_capture, materialize, plan_apply, take_baseline,
};

const OPTIONS: &str = "version:3465\nrenderDistance:12\nguiScale:0\nlang:en_us\nfullscreen:false\nkey_key.jump:key.keyboard.space\n";
const SODIUM: &str = "{\n  \"quality\": {\n    \"weather_quality\": \"DEFAULT\"\n  },\n  \"advanced\": {\n    \"cpu_render_ahead_limit\": 3\n  }\n}\n";
const FORGE: &str = "# Configuração do cliente\n[client]\n\t#Mostrar o aviso\n\tshowWarning = true\n\tmaxItems = 64\n";

/// O pack padrão: options.txt, duas configs e um script.
fn base_pack() -> TestPack {
    TestPack::default()
        .with_file("options.txt", OPTIONS)
        .with_file("config/sodium-options.json", SODIUM)
        .with_file("config/Pasta com espaço/ação-client.toml", FORGE)
        .with_file(
            "kubejs/server_scripts/receitas.js",
            "ServerEvents.recipes(e => {})\n",
        )
}

struct Lab {
    _dir: tempfile::TempDir,
    pack: std::path::PathBuf,
    instance: InstanceDirs,
    cache: std::path::PathBuf,
}

impl Lab {
    async fn new(pack: &TestPack) -> Self {
        let lab = Self::unprepared(pack);
        lab.materialize().await;
        lab
    }

    /// O pack gravado, com `alias = dest` no item `file` do índice, e a instância materializada.
    async fn with_alias(pack: &TestPack, file: &str, dest: &str) -> Self {
        let lab = Self::unprepared(pack);
        lab.set_alias(file, dest);
        lab.materialize().await;
        lab
    }

    /// Põe `alias = dest` no item `file` do índice do pack.
    fn set_alias(&self, file: &str, dest: &str) {
        let index = self.pack.join("index.toml");
        let line = format!("file = \"{file}\"\n");
        let text = fs::read_to_string(&index).unwrap();
        assert!(text.contains(&line));
        fs::write(
            &index,
            text.replace(&line, &format!("{line}alias = \"{dest}\"\n")),
        )
        .unwrap();
    }

    fn unprepared(pack: &TestPack) -> Self {
        let dir = temp_dir();
        let lab = Self {
            pack: dir.path().join("Meu pack ç"),
            instance: dirs(&dir.path().join("instância de teste")),
            cache: dir.path().join("cache"),
            _dir: dir,
        };
        pack.write_to(&lab.pack, "http://127.0.0.1:1");
        lab
    }

    async fn materialize(&self) {
        materialize_ok(
            &sources(&self.cache, None),
            &self.pack,
            &self.instance,
            &MaterializeOptions::default(),
        )
        .await;
    }

    /// Materializa e devolve se pediu revisão (algum arquivo seria sobrescrito).
    async fn materialize_needs_review(&self) -> bool {
        let outcome = materialize(
            &sources(&self.cache, None),
            &self.pack,
            &self.instance,
            &MaterializeOptions {
                on_modified: OnModified::Pause,
                ..MaterializeOptions::default()
            },
            &warden_core::NoProgress,
            &warden_core::CancellationToken::new(),
        )
        .await
        .unwrap();
        matches!(outcome, Outcome::NeedsReview(_))
    }

    fn game(&self, relative: &str) -> std::path::PathBuf {
        self.instance.game_dir.join(relative)
    }

    /// O jogo grava o arquivo (com a data de modificação depois da linha de base).
    fn play_write(&self, relative: &str, contents: &[u8]) {
        let path = self.game(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, contents).unwrap();
        let later = SystemTime::now() + Duration::from_secs(5);
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(later)
            .unwrap();
    }

    fn baseline(&self) {
        take_baseline(&self.instance, &self.pack).unwrap();
    }

    fn capture(&self) -> warden_instance::Capture {
        capture_after_exit(&self.instance, &self.pack, "sessao-1")
            .unwrap()
            .expect("captura")
            .capture
    }

    /// Grava o plano no pack como a `PackTransaction` gravaria (índice com os hashes novos).
    fn write_plan(&self, pack: &TestPack, plan: &warden_instance::ApplyPlan) -> TestPack {
        let mut next = pack.clone();
        for (path, bytes) in &plan.writes {
            next.files.insert(
                path.clone(),
                (bytes.clone(), next.files.get(path).is_some_and(|f| f.1)),
            );
        }
        for path in &plan.deletes {
            next.files.remove(path);
        }
        next.write_to(&self.pack, "http://127.0.0.1:1");
        next
    }
}

fn paths(capture: &warden_instance::Capture) -> Vec<(&str, CaptureGroup)> {
    capture
        .files
        .iter()
        .map(|file| (file.path.as_str(), file.group))
        .collect()
}

fn pack_sha(lab: &Lab, relative: &str) -> Option<String> {
    use sha2::Digest as _;
    fs::read(lab.pack.join(relative))
        .ok()
        .map(|bytes| hex::encode(sha2::Sha256::digest(bytes)))
}

#[tokio::test]
async fn distancia_de_renderizacao_vira_uma_linha_no_options_do_pack() {
    // CA-T15-01.
    let pack = base_pack();
    let lab = Lab::new(&pack).await;
    lab.baseline();
    lab.play_write(
        "options.txt",
        b"version:3700\nrenderDistance:16\nguiScale:0\nlang:en_us\nfullscreen:true\nkey_key.jump:key.keyboard.space\ntutorialStep:none\n",
    );
    let capture = lab.capture();
    assert_eq!(paths(&capture), [("options.txt", CaptureGroup::Options)]);
    let options = &capture.files[0];
    assert_eq!(options.options.len(), 1);
    assert_eq!(options.options[0].key, "renderDistance");
    assert_eq!(options.options[0].before.as_deref(), Some("12"));
    assert_eq!(options.options[0].after, "16");
    assert!(options.options[0].selected);
    assert_eq!(options.hidden_volatile, 3);
    assert!(capture.needs_review());

    let request = CaptureApplyRequest {
        session_id: "sessao-1".into(),
        files: Vec::new(),
        option_keys: vec!["renderDistance".into()],
        expected_options_sha256: pack_sha(&lab, "options.txt"),
    };
    let plan = plan_apply(&lab.instance, &lab.pack, &request).unwrap();
    assert_eq!(plan.count, 1);
    let written = String::from_utf8(plan.writes["options.txt"].clone()).unwrap();
    let changed: Vec<(&str, &str)> = OPTIONS
        .lines()
        .zip(written.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(changed, [("renderDistance:12", "renderDistance:16")]);
    assert_eq!(written.lines().count(), OPTIONS.lines().count());

    lab.write_plan(&pack, &plan);
    let restored = finish_apply(&lab.instance, &lab.pack, "sessao-1", &plan).unwrap();
    assert_eq!(restored, ["options.txt"]);
    assert_eq!(
        load_capture(&lab.instance.state_dir)
            .unwrap()
            .unwrap()
            .status,
        CaptureStatus::Applied { count: 1 }
    );
    // A próxima cópia do pack passa sem pedir revisão.
    assert!(!lab.materialize_needs_review().await);
    assert_eq!(
        fs::read_to_string(lab.game("options.txt")).unwrap(),
        written
    );
}

#[tokio::test]
async fn config_so_reformatada_nao_aparece_e_volta_ao_pack() {
    // CA-T15-02.
    let lab = Lab::new(&base_pack()).await;
    lab.baseline();
    // O Forge reescreve com outro recuo, sem o comentário e com a ordem trocada.
    lab.play_write(
        "config/Pasta com espaço/ação-client.toml",
        b"[client]\r\n    maxItems = 64\r\n    showWarning = true\r\n",
    );
    lab.play_write(
        "config/sodium-options.json",
        br#"{"advanced":{"cpu_render_ahead_limit":3},"quality":{"weather_quality":"DEFAULT"}}"#,
    );
    let outcome = capture_after_exit(&lab.instance, &lab.pack, "sessao-1")
        .unwrap()
        .unwrap();
    assert!(
        outcome.capture.files.is_empty(),
        "{:?}",
        outcome.capture.files
    );
    assert_eq!(outcome.capture.reformatted, 2);
    assert!(!outcome.capture.needs_review());
    assert_eq!(outcome.restored.len(), 2);
    assert!(!lab.materialize_needs_review().await);
}

#[tokio::test]
async fn sempre_ignorados_nunca_aparecem() {
    // CA-T15-03 e CA-T15-06.
    let lab = Lab::new(&base_pack()).await;
    lab.play_write("config/spark/tmp-antigo/x", b"antes");
    lab.baseline();
    for path in [
        "logs/latest.log",
        "crash-reports/crash.txt",
        "saves/Mundo de teste/level.dat",
        "screenshots/a.png",
        "usercache.json",
        "config/spark/perfil.sparkprofile",
        "config/spark/heap.sparkheap",
        "config/spark/tmp123",
        "config/spark/tmp-antigo/x",
        "kubejs/config/web_server.json",
        ".probe/types.d.ts",
        ".vscode/settings.json",
        "local/kubejs/exported/x.json",
        "kubejs/exported/tags.json",
        "journeymap/data/x.dat",
        "config/x-1.toml.bak",
        ".fabric/remappedJars/a.jar",
    ] {
        lab.play_write(path, b"depois");
    }
    let capture = lab.capture();
    assert!(capture.files.is_empty(), "{:?}", paths(&capture));
}

#[tokio::test]
async fn jar_na_pasta_de_mods_nunca_vai_para_o_pack() {
    // CA-T15-04.
    let lab = Lab::new(&base_pack()).await;
    lab.baseline();
    lab.play_write("mods/jei-1.20.1-forge 15.jar", b"PK\x03\x04jar");
    let capture = lab.capture();
    assert_eq!(
        paths(&capture),
        [("mods/jei-1.20.1-forge 15.jar", CaptureGroup::Mod)]
    );
    let jar = &capture.files[0];
    assert_eq!(jar.change, CaptureChange::Added);
    assert_eq!(jar.pack_path, None);
    assert!(!jar.selected);
    assert!(!capture.needs_review());
    let error = plan_apply(
        &lab.instance,
        &lab.pack,
        &CaptureApplyRequest {
            session_id: "sessao-1".into(),
            files: vec![CaptureDecision {
                path: "mods/jei-1.20.1-forge 15.jar".into(),
                resolution: CaptureResolution::Take,
                expected_pack_sha256: None,
            }],
            option_keys: Vec::new(),
            expected_options_sha256: None,
        },
    )
    .unwrap_err();
    assert!(
        matches!(error, CaptureError::InvalidItem { .. }),
        "{error:?}"
    );
    assert!(!lab.pack.join("mods/jei-1.20.1-forge 15.jar").exists());
}

#[tokio::test]
async fn conflito_de_tres_vias_quando_pack_e_jogo_mudam() {
    // CA-T15-05.
    let pack = base_pack();
    let lab = Lab::new(&pack).await;
    lab.baseline();
    // No jogo: muda a qualidade do tempo. No pack (pelo editor, com o jogo aberto): muda outra
    // chave.
    lab.play_write(
        "config/sodium-options.json",
        SODIUM.replace("DEFAULT", "FANCY").as_bytes(),
    );
    let pack_edit = SODIUM.replace(
        "\"cpu_render_ahead_limit\": 3",
        "\"cpu_render_ahead_limit\": 5",
    );
    fs::write(lab.pack.join("config/sodium-options.json"), &pack_edit).unwrap();

    let capture = lab.capture();
    assert_eq!(
        paths(&capture),
        [("config/sodium-options.json", CaptureGroup::PackConfig)]
    );
    assert_eq!(capture.files[0].values[0].key, "quality.weather_quality");
    let view = capture_view(&lab.instance, &lab.pack).unwrap().unwrap();
    let conflict = view.files[0].conflict.clone().expect("conflito");
    assert!(conflict.mergeable);
    assert_eq!(
        conflict.pack_values[0].key,
        "advanced.cpu_render_ahead_limit"
    );
    assert_eq!(conflict.pack_values[0].after.as_deref(), Some("5"));

    let texts = capture_texts(
        &lab.instance,
        &lab.pack,
        "sessao-1",
        "config/sodium-options.json",
    )
    .unwrap();
    assert_eq!(texts.base.as_deref(), Some(SODIUM));
    assert_eq!(texts.pack.as_deref(), Some(pack_edit.as_str()));
    assert!(texts.instance.unwrap().contains("FANCY"));

    let decision = |resolution, sha| CaptureApplyRequest {
        session_id: "sessao-1".into(),
        files: vec![CaptureDecision {
            path: "config/sodium-options.json".into(),
            resolution,
            expected_pack_sha256: sha,
        }],
        option_keys: Vec::new(),
        expected_options_sha256: None,
    };
    // O pack mudou de novo depois que a lista foi mostrada: nada é gravado.
    let stale = plan_apply(
        &lab.instance,
        &lab.pack,
        &decision(
            CaptureResolution::Merge,
            view.files[0].file.before_sha256.clone(),
        ),
    )
    .unwrap_err();
    assert!(matches!(stale, CaptureError::Stale { .. }), "{stale:?}");

    let plan = plan_apply(
        &lab.instance,
        &lab.pack,
        &decision(CaptureResolution::Merge, view.files[0].pack_sha256.clone()),
    )
    .unwrap();
    let merged = String::from_utf8(plan.writes["config/sodium-options.json"].clone()).unwrap();
    assert!(merged.contains("FANCY") && merged.contains("\"cpu_render_ahead_limit\": 5"));

    // "Manter a do pack" não grava nada.
    let keep = plan_apply(
        &lab.instance,
        &lab.pack,
        &decision(
            CaptureResolution::KeepPack,
            view.files[0].pack_sha256.clone(),
        ),
    )
    .unwrap();
    assert!(keep.writes.is_empty());
}

const LIMITS: &str = "config/limites.toml";

/// Confere que a edição do pack (`a = 5`) aparece como conflito e que "Juntar as duas" fica com
/// ela e com a mudança do jogo (`b = 2`). A instância começou o teste com `a = 1`, `b = 1`.
fn assert_pack_edit_survives(lab: &Lab) {
    lab.capture();
    let view = capture_view(&lab.instance, &lab.pack).unwrap().unwrap();
    assert_eq!(view.files.len(), 1);
    assert_eq!(view.files[0].file.group, CaptureGroup::PackConfig);
    let conflict = view.files[0].conflict.clone().expect("conflito");
    assert!(conflict.mergeable);
    assert_eq!(conflict.pack_values.len(), 1);
    assert_eq!(conflict.pack_values[0].key, "a");
    assert_eq!(conflict.pack_values[0].before.as_deref(), Some("1"));
    assert_eq!(conflict.pack_values[0].after.as_deref(), Some("5"));
    let plan = plan_apply(
        &lab.instance,
        &lab.pack,
        &CaptureApplyRequest {
            session_id: "sessao-1".into(),
            files: vec![CaptureDecision {
                path: LIMITS.into(),
                resolution: CaptureResolution::Merge,
                expected_pack_sha256: view.files[0].pack_sha256.clone(),
            }],
            option_keys: Vec::new(),
            expected_options_sha256: None,
        },
    )
    .unwrap();
    assert_eq!(plan.writes[LIMITS], b"a = 5\nb = 2\n");
}

/// instance-2: com `preserve = true`, a cópia do pack não atualiza a instância, e o teste começa
/// com a versão antiga do arquivo.
#[tokio::test]
async fn conflito_quando_o_preserve_deixou_a_instancia_com_a_versao_antiga() {
    let pack = base_pack().with_preserved(LIMITS, "a = 1\nb = 1\n");
    let lab = Lab::new(&pack).await;
    pack.with_preserved(LIMITS, "a = 5\nb = 1\n")
        .write_to(&lab.pack, "http://127.0.0.1:1");
    lab.materialize().await;
    assert_eq!(fs::read(lab.game(LIMITS)).unwrap(), b"a = 1\nb = 1\n");
    lab.baseline();
    lab.play_write(LIMITS, b"a = 1\nb = 2\n");
    assert_pack_edit_survives(&lab);
}

/// instance-2: a config foi salva no pack durante a preparação do teste, depois da cópia e antes
/// da linha de base.
#[tokio::test]
async fn conflito_quando_o_pack_mudou_entre_a_copia_e_a_linha_de_base() {
    let lab = Lab::new(&base_pack().with_file(LIMITS, "a = 1\nb = 1\n")).await;
    fs::write(lab.pack.join(LIMITS), "a = 5\nb = 1\n").unwrap();
    lab.baseline();
    lab.play_write(LIMITS, b"a = 1\nb = 2\n");
    assert_pack_edit_survives(&lab);
}

/// instance-2: sem comparação por valor (script) ou com o arquivo apagado de um dos lados, o
/// conflito aparece, mas não dá para juntar.
#[tokio::test]
async fn instancia_antiga_sem_como_juntar_ainda_e_conflito() {
    const SCRIPT: &str = "kubejs/server_scripts/receitas.js";
    const GONE_IN_PACK: &str = "config/sai-do-pack.toml";
    let lab = Lab::new(
        &base_pack()
            .with_file(LIMITS, "a = 1\n")
            .with_file(GONE_IN_PACK, "a = 1\n"),
    )
    .await;
    fs::write(lab.pack.join(SCRIPT), "// editado no pack\n").unwrap();
    fs::write(lab.pack.join(LIMITS), "a = 5\n").unwrap();
    fs::remove_file(lab.pack.join(GONE_IN_PACK)).unwrap();
    lab.baseline();
    lab.play_write(SCRIPT, b"// editado no jogo\n");
    lab.play_write(GONE_IN_PACK, b"a = 2\n");
    fs::remove_file(lab.game(LIMITS)).unwrap();
    lab.capture();
    let view = capture_view(&lab.instance, &lab.pack).unwrap().unwrap();
    let conflicts: BTreeMap<&str, Option<bool>> = view
        .files
        .iter()
        .map(|file| {
            let mergeable = file.conflict.as_ref().map(|conflict| conflict.mergeable);
            (file.file.path.as_str(), mergeable)
        })
        .collect();
    assert_eq!(
        conflicts,
        BTreeMap::from([
            (LIMITS, Some(false)),
            (GONE_IN_PACK, Some(false)),
            (SCRIPT, Some(false)),
        ])
    );
}

/// instance-2: arquivo do pack fora das pastas de config, sem o conteúdo guardado: trazer também
/// gravaria o arquivo inteiro do jogo por cima da edição do pack.
#[tokio::test]
async fn conflito_em_arquivo_do_pack_fora_das_pastas_de_config() {
    const BEFORE: &str = "journeymap/config/antes.config";
    const DURING: &str = "journeymap/config/durante.config";
    const INTACT: &str = "journeymap/config/intacto.config";
    let lab = Lab::new(
        &base_pack()
            .with_file(BEFORE, "a=1\n")
            .with_file(DURING, "a=1\n")
            .with_file(INTACT, "a=1\n"),
    )
    .await;
    // Um editado entre a cópia e a linha de base; o outro, com o jogo aberto.
    fs::write(lab.pack.join(BEFORE), "a=5\n").unwrap();
    lab.baseline();
    fs::write(lab.pack.join(DURING), "a=5\n").unwrap();
    for path in [BEFORE, DURING, INTACT] {
        lab.play_write(path, b"a=2\n");
    }
    lab.capture();
    let view = capture_view(&lab.instance, &lab.pack).unwrap().unwrap();
    let conflicts: BTreeMap<&str, Option<bool>> = view
        .files
        .iter()
        .map(|file| {
            assert_eq!(file.file.group, CaptureGroup::PackConfig);
            let mergeable = file.conflict.as_ref().map(|conflict| conflict.mergeable);
            (file.file.path.as_str(), mergeable)
        })
        .collect();
    assert_eq!(
        conflicts,
        BTreeMap::from([(BEFORE, Some(false)), (DURING, Some(false)), (INTACT, None)])
    );
}

/// instance-2: com `alias` no índice, o arquivo tem outro nome no pack. É esse o arquivo comparado
/// e gravado, também fora das pastas de config.
#[tokio::test]
async fn arquivo_com_alias_fora_das_pastas_de_config_compara_e_grava_no_original() {
    const SOURCE: &str = "modelos/mapa.config";
    const DEST: &str = "journeymap/config/mapa.config";
    let pack = base_pack().with_file(SOURCE, "a=1\n");
    let lab = Lab::with_alias(&pack, SOURCE, DEST).await;
    assert_eq!(fs::read(lab.game(DEST)).unwrap(), b"a=1\n");
    lab.baseline();
    lab.play_write(DEST, b"a=2\n");
    lab.capture();
    let view = capture_view(&lab.instance, &lab.pack).unwrap().unwrap();
    assert_eq!(view.files.len(), 1);
    assert_eq!(view.files[0].file.pack_path.as_deref(), Some(SOURCE));
    assert_eq!(view.files[0].pack_sha256, pack_sha(&lab, SOURCE));
    assert!(view.files[0].conflict.is_none());

    fs::write(lab.pack.join(SOURCE), "a=5\n").unwrap();
    let view = capture_view(&lab.instance, &lab.pack).unwrap().unwrap();
    assert!(!view.files[0].conflict.as_ref().unwrap().mergeable);
    let plan = plan_apply(
        &lab.instance,
        &lab.pack,
        &CaptureApplyRequest {
            session_id: "sessao-1".into(),
            files: vec![CaptureDecision {
                path: DEST.into(),
                resolution: CaptureResolution::Take,
                expected_pack_sha256: view.files[0].pack_sha256.clone(),
            }],
            option_keys: Vec::new(),
            expected_options_sha256: None,
        },
    )
    .unwrap();
    assert_eq!(
        plan.writes,
        BTreeMap::from([(SOURCE.to_owned(), b"a=2\n".to_vec())])
    );
}

/// instance-2: a instância antiga só é conflito se trazer o arquivo do jogo apagaria algum valor
/// do pack.
#[tokio::test]
async fn sem_conflito_quando_o_pack_tem_os_mesmos_valores_da_instancia() {
    const BACK: &str = "config/voltou.toml";
    let lab = Lab::new(
        &base_pack()
            .with_file(LIMITS, "a = 1\nb = 1\n")
            .with_file(BACK, "a = 1\nb = 1\n"),
    )
    .await;
    // Um só com a formatação diferente; o outro editado e devolvido durante o teste.
    fs::write(lab.pack.join(LIMITS), "# nota\nb = 1\na = 1\n").unwrap();
    fs::write(lab.pack.join(BACK), "a = 5\nb = 1\n").unwrap();
    lab.baseline();
    lab.play_write(LIMITS, b"a = 1\nb = 2\n");
    lab.play_write(BACK, b"a = 1\nb = 2\n");
    fs::write(lab.pack.join(BACK), "a = 1\nb = 1\n").unwrap();
    lab.capture();
    let view = capture_view(&lab.instance, &lab.pack).unwrap().unwrap();
    assert_eq!(view.files.len(), 2);
    for file in &view.files {
        assert!(file.conflict.is_none(), "{file:?}");
    }
}

/// acab-16: a config que o jogo criou e que também foi posta no pack durante o teste é conflito,
/// a não ser que trazer não apague nada: o pack não tem o arquivo, tem o mesmo do jogo, ou tem o
/// mesmo que o jogo tinha no início do teste.
#[tokio::test]
async fn config_criada_pelo_jogo_que_tambem_esta_no_pack_e_conflito() {
    let lab = Lab::new(&base_pack()).await;
    // Já existia na instância, sem ter vindo do pack.
    lab.play_write("config/antiga.toml", b"a = 1\n");
    lab.play_write("config/do-inicio.toml", b"a = 1\n");
    lab.baseline();
    lab.play_write("config/antiga.toml", b"a = 2\n");
    lab.play_write("config/do-inicio.toml", b"a = 2\n");
    lab.play_write("config/diferente.toml", b"a = 2\n");
    lab.play_write("config/igual.toml", b"a = 2\n");
    lab.play_write("config/so-no-jogo.toml", b"a = 2\n");
    for (name, text) in [
        ("antiga", "a = 5\n"),
        ("do-inicio", "a = 1\n"),
        ("diferente", "a = 5\n"),
        ("igual", "a = 2\n"),
    ] {
        fs::write(lab.pack.join(format!("config/{name}.toml")), text).unwrap();
    }
    lab.capture();
    let view = capture_view(&lab.instance, &lab.pack).unwrap().unwrap();
    let conflicts: BTreeMap<&str, Option<(usize, bool)>> = view
        .files
        .iter()
        .map(|file| {
            assert_eq!(file.file.group, CaptureGroup::Generated);
            assert!(!file.file.selected);
            let conflict = file.conflict.as_ref();
            (
                file.file.path.as_str(),
                conflict.map(|conflict| (conflict.pack_values.len(), conflict.mergeable)),
            )
        })
        .collect();
    assert_eq!(
        conflicts,
        BTreeMap::from([
            ("config/antiga.toml", Some((0, false))),
            ("config/diferente.toml", Some((0, false))),
            ("config/do-inicio.toml", None),
            ("config/igual.toml", None),
            ("config/so-no-jogo.toml", None),
        ])
    );
    assert!(!view.needs_review);
}

/// acab-17: a opção apagada no pack durante o teste entra no que mudou no pack.
#[tokio::test]
async fn opcao_apagada_no_pack_durante_o_teste_entra_no_conflito() {
    let lab = Lab::new(&base_pack()).await;
    lab.baseline();
    lab.play_write(
        "options.txt",
        OPTIONS.replace("guiScale:0", "guiScale:3").as_bytes(),
    );
    fs::write(
        lab.pack.join("options.txt"),
        OPTIONS
            .replace("guiScale:0\n", "")
            .replace("renderDistance:12", "renderDistance:10"),
    )
    .unwrap();
    lab.capture();
    let view = capture_view(&lab.instance, &lab.pack).unwrap().unwrap();
    let conflict = view.files[0].conflict.as_ref().expect("conflito");
    let values: BTreeMap<&str, (Option<&str>, Option<&str>)> = conflict
        .pack_values
        .iter()
        .map(|value| {
            (
                value.key.as_str(),
                (value.before.as_deref(), value.after.as_deref()),
            )
        })
        .collect();
    assert_eq!(
        values,
        BTreeMap::from([
            ("guiScale", (Some("0"), None)),
            ("renderDistance", (Some("12"), Some("10"))),
        ])
    );
}

/// acab-70: com `preserve = true` o teste começa com o `options.txt` antigo. A opção mudada no jogo
/// que no pack já tinha outro valor entra no conflito; a que era igual nos dois lados e a que o
/// jogo não mexeu ficam fora.
#[tokio::test]
async fn opcao_com_outro_valor_no_pack_antes_do_teste_entra_no_conflito() {
    let pack = base_pack().with_preserved("options.txt", OPTIONS);
    let lab = Lab::new(&pack).await;
    let newer = OPTIONS
        .replace("guiScale:0", "guiScale:2")
        .replace("lang:en_us", "lang:pt_br");
    pack.with_preserved("options.txt", &newer)
        .write_to(&lab.pack, "http://127.0.0.1:1");
    lab.materialize().await;
    assert_eq!(
        fs::read(lab.game("options.txt")).unwrap(),
        OPTIONS.as_bytes()
    );
    lab.baseline();
    lab.play_write(
        "options.txt",
        OPTIONS
            .replace("guiScale:0", "guiScale:3")
            .replace("renderDistance:12", "renderDistance:16")
            .as_bytes(),
    );
    lab.capture();
    assert_only_gui_scale_differs_in_pack(&lab);
}

/// acab-70: o `options.txt` só existia na instância e foi posto no pack com o jogo aberto. A opção
/// que o pack não tem não entra: não há valor do pack a trocar.
#[tokio::test]
async fn opcoes_postas_no_pack_com_o_jogo_aberto_mostram_o_valor_do_pack() {
    let lab = Lab::new(&TestPack::default().with_file("config/a.toml", "a = 1\n")).await;
    lab.play_write("options.txt", OPTIONS.as_bytes());
    lab.baseline();
    fs::write(lab.pack.join("options.txt"), "guiScale:2\n").unwrap();
    lab.play_write(
        "options.txt",
        OPTIONS
            .replace("guiScale:0", "guiScale:3")
            .replace("renderDistance:12", "renderDistance:16")
            .as_bytes(),
    );
    lab.capture();
    assert_only_gui_scale_differs_in_pack(&lab);
}

/// O jogo mudou `guiScale` (0 → 3) e `renderDistance`; só o `guiScale` tem outro valor (2) no pack.
fn assert_only_gui_scale_differs_in_pack(lab: &Lab) {
    let view = capture_view(&lab.instance, &lab.pack).unwrap().unwrap();
    assert_eq!(view.files.len(), 1);
    assert_eq!(view.files[0].file.group, CaptureGroup::Options);
    assert_eq!(view.files[0].file.options.len(), 2);
    let conflict = view.files[0].conflict.as_ref().expect("conflito");
    assert!(conflict.mergeable);
    let values: Vec<_> = conflict
        .pack_values
        .iter()
        .map(|value| {
            (
                value.key.as_str(),
                value.before.as_deref(),
                value.after.as_deref(),
            )
        })
        .collect();
    assert_eq!(values, [("guiScale", Some("0"), Some("2"))]);
}

#[tokio::test]
async fn sem_conflito_quando_so_o_jogo_mudou() {
    let lab = Lab::new(&base_pack()).await;
    lab.baseline();
    lab.play_write(
        "config/sodium-options.json",
        SODIUM.replace("DEFAULT", "FANCY").as_bytes(),
    );
    let view = {
        lab.capture();
        capture_view(&lab.instance, &lab.pack).unwrap().unwrap()
    };
    assert!(view.files[0].conflict.is_none());
    assert!(view.files[0].file.selected);
    assert!(view.needs_review);
}

#[tokio::test]
async fn descartar_devolve_as_configs_do_pack_e_mantem_o_resto() {
    let lab = Lab::new(&base_pack()).await;
    lab.baseline();
    lab.play_write(
        "config/sodium-options.json",
        SODIUM.replace("DEFAULT", "FANCY").as_bytes(),
    );
    lab.play_write("config/jade/plugins.json", b"{\"a\": true}\n");
    let capture = lab.capture();
    assert_eq!(
        paths(&capture),
        [
            ("config/sodium-options.json", CaptureGroup::PackConfig),
            ("config/jade/plugins.json", CaptureGroup::Generated),
        ]
    );
    assert!(!capture.files[1].selected);
    // Antes de decidir, a próxima cópia do pack para e pede revisão.
    assert!(lab.materialize_needs_review().await);

    let restored = discard(&lab.instance, &lab.pack, "sessao-1").unwrap();
    assert_eq!(restored, ["config/sodium-options.json"]);
    assert!(lab.game("config/jade/plugins.json").is_file());
    assert_eq!(
        load_capture(&lab.instance.state_dir)
            .unwrap()
            .unwrap()
            .status,
        CaptureStatus::Discarded
    );
    assert!(!lab.materialize_needs_review().await);
    assert_eq!(
        fs::read_to_string(lab.game("config/sodium-options.json")).unwrap(),
        SODIUM
    );
    // Descartar de novo: já foi revisada.
    assert!(matches!(
        discard(&lab.instance, &lab.pack, "sessao-1"),
        Err(CaptureError::AlreadyResolved)
    ));
}

/// "Tirar do pack" entre o teste e o "Descartar" (ADR-0172): a config saiu do pack e do manifesto
/// da instância, e a versão do teste é a única que resta.
#[tokio::test]
async fn descartar_nao_apaga_a_config_que_saiu_do_pack_depois_do_teste() {
    let lab = Lab::new(&base_pack()).await;
    lab.baseline();
    let played = SODIUM.replace("DEFAULT", "FANCY");
    lab.play_write("config/sodium-options.json", played.as_bytes());
    lab.capture();

    fs::remove_file(lab.pack.join("config/sodium-options.json")).unwrap();
    let mut manifest = Manifest::load(&lab.instance.state_dir).unwrap();
    manifest.files.remove("config/sodium-options.json").unwrap();
    manifest.save_if_changed(&lab.instance.state_dir).unwrap();

    let restored = discard(&lab.instance, &lab.pack, "sessao-1").unwrap();
    assert!(restored.is_empty(), "apagou {restored:?} do teste");
    assert_eq!(
        fs::read_to_string(lab.game("config/sodium-options.json")).unwrap(),
        played
    );
}

#[tokio::test]
async fn trazer_so_o_escolhido_e_o_resto_volta_ao_pack() {
    let pack = base_pack();
    let lab = Lab::new(&pack).await;
    lab.baseline();
    lab.play_write(
        "config/sodium-options.json",
        SODIUM.replace("DEFAULT", "FANCY").as_bytes(),
    );
    // CRLF e caminho com espaço e acento.
    lab.play_write(
        "config/Pasta com espaço/ação-client.toml",
        FORGE.replace("64", "128").replace('\n', "\r\n").as_bytes(),
    );
    lab.play_write(
        "saves/Mundo de teste/serverconfig/create-server.toml",
        b"[x]\na = 2\n",
    );
    lab.play_write(
        "kubejs/server_scripts/receitas.js",
        b"ServerEvents.recipes(e => { e.remove({}) })\n",
    );
    let capture = lab.capture();
    assert_eq!(
        paths(&capture),
        [
            (
                "config/Pasta com espaço/ação-client.toml",
                CaptureGroup::PackConfig
            ),
            ("config/sodium-options.json", CaptureGroup::PackConfig),
            (
                "kubejs/server_scripts/receitas.js",
                CaptureGroup::PackConfig
            ),
            (
                "saves/Mundo de teste/serverconfig/create-server.toml",
                CaptureGroup::WorldConfig
            ),
        ]
    );
    let toml = &capture.files[0];
    assert_eq!(toml.values.len(), 1);
    assert_eq!(toml.values[0].key, "client.maxItems");
    assert_eq!(toml.values[0].before.as_deref(), Some("64"));
    assert_eq!(toml.values[0].after.as_deref(), Some("128"));
    // Script alterado aparece como config, com diferença de texto.
    assert!(capture.files[2].text && capture.files[2].values.is_empty());
    let world = &capture.files[3];
    assert!(!world.selected);
    assert_eq!(
        world.pack_path.as_deref(),
        Some("defaultconfigs/create-server.toml")
    );

    let view = capture_view(&lab.instance, &lab.pack).unwrap().unwrap();
    let sha: BTreeMap<String, Option<String>> = view
        .files
        .iter()
        .map(|file| (file.file.path.clone(), file.pack_sha256.clone()))
        .collect();
    let take = |path: &str| CaptureDecision {
        path: path.into(),
        resolution: CaptureResolution::Take,
        expected_pack_sha256: sha[path].clone(),
    };
    let plan = plan_apply(
        &lab.instance,
        &lab.pack,
        &CaptureApplyRequest {
            session_id: "sessao-1".into(),
            files: vec![
                take("config/Pasta com espaço/ação-client.toml"),
                take("saves/Mundo de teste/serverconfig/create-server.toml"),
            ],
            option_keys: Vec::new(),
            expected_options_sha256: None,
        },
    )
    .unwrap();
    assert_eq!(plan.count, 2);
    assert_eq!(
        plan.writes.keys().collect::<Vec<_>>(),
        [
            "config/Pasta com espaço/ação-client.toml",
            "defaultconfigs/create-server.toml"
        ]
    );
    assert!(
        plan.writes["config/Pasta com espaço/ação-client.toml"].ends_with(b"maxItems = 128\r\n")
    );
    lab.write_plan(&pack, &plan);
    let mut restored = finish_apply(&lab.instance, &lab.pack, "sessao-1", &plan).unwrap();
    restored.sort();
    assert_eq!(
        restored,
        [
            "config/sodium-options.json",
            "kubejs/server_scripts/receitas.js"
        ]
    );
    assert!(!lab.materialize_needs_review().await);
    assert_eq!(
        fs::read(lab.game("config/Pasta com espaço/ação-client.toml")).unwrap(),
        plan.writes["config/Pasta com espaço/ação-client.toml"]
    );
    assert_eq!(
        fs::read_to_string(lab.game("config/sodium-options.json")).unwrap(),
        SODIUM
    );
}

#[tokio::test]
async fn opcoes_criadas_no_primeiro_teste_viram_arquivo_gerado() {
    // Sem options.txt no início, o arquivo inteiro aparece desmarcado (não chave a chave).
    let lab = Lab::new(&TestPack::default().with_file("config/a.toml", "a = 1\n")).await;
    lab.baseline();
    lab.play_write("options.txt", OPTIONS.as_bytes());
    lab.play_write("resourcepacks/Faithful/pack.mcmeta", b"{}");
    lab.play_write("resourcepacks/Faithful/assets/x.png", b"png");
    lab.play_write("saves/Novo mundo/datapacks/meu.zip", b"zip");
    let capture = lab.capture();
    assert_eq!(
        paths(&capture),
        [
            ("resourcepacks/Faithful", CaptureGroup::Resource),
            ("saves/Novo mundo/datapacks/meu.zip", CaptureGroup::Datapack),
            ("options.txt", CaptureGroup::Generated),
        ]
    );
    assert!(capture.files.iter().all(|file| !file.selected));
    assert!(!capture.needs_review());
}

#[tokio::test]
async fn opcoes_fora_do_pack_criam_options_so_com_as_chaves_escolhidas() {
    let lab = Lab::new(&TestPack::default().with_file("config/a.toml", "a = 1\n")).await;
    lab.play_write("options.txt", OPTIONS.replace('\n', "\r\n").as_bytes());
    lab.baseline();
    lab.play_write(
        "options.txt",
        OPTIONS
            .replace("renderDistance:12", "renderDistance:16")
            .replace("guiScale:0", "guiScale:3")
            .replace('\n', "\r\n")
            .as_bytes(),
    );
    let capture = lab.capture();
    assert_eq!(paths(&capture), [("options.txt", CaptureGroup::Options)]);
    assert!(!capture.files[0].managed);
    let plan = plan_apply(
        &lab.instance,
        &lab.pack,
        &CaptureApplyRequest {
            session_id: "sessao-1".into(),
            files: Vec::new(),
            option_keys: vec!["guiScale".into()],
            expected_options_sha256: None,
        },
    )
    .unwrap();
    assert_eq!(plan.writes["options.txt"], b"guiScale:3\r\n");
}

#[tokio::test]
async fn sem_linha_de_base_nao_ha_captura() {
    let lab = Lab::new(&base_pack()).await;
    assert!(
        capture_after_exit(&lab.instance, &lab.pack, "s")
            .unwrap()
            .is_none()
    );
    assert!(capture_view(&lab.instance, &lab.pack).unwrap().is_none());
    // Uma linha de base nova apaga a captura anterior.
    lab.baseline();
    lab.play_write("config/novo.toml", b"a = 1\n");
    lab.capture();
    lab.baseline();
    assert!(load_capture(&lab.instance.state_dir).unwrap().is_none());
}

#[test]
fn caminho_do_pack_nao_vaza_nos_erros() {
    let dir = temp_dir();
    let instance = dirs(&dir.path().join("x"));
    fs::create_dir_all(instance.state_dir.join("baseline")).unwrap();
    // A captura é uma pasta: a leitura falha.
    fs::create_dir_all(instance.state_dir.join("baseline/capture.json")).unwrap();
    let error = load_capture(&instance.state_dir).unwrap_err().to_string();
    let home = dir.path().to_string_lossy().into_owned();
    assert!(!error.contains(&home), "{error}");
    assert!(
        error.contains("instância/state/baseline/capture.json"),
        "{error}"
    );
    let _ = Path::new(&home);
}

/// ADR-0067: o `options.txt` (e o minimapa) são pessoais. O que o jogo muda neles não aparece
/// como candidato ao pack, a captura não pede revisão por eles, e a cópia seguinte do pack não os
/// sobrescreve nem pede revisão, mesmo com o `options.txt` ainda no pack.
#[tokio::test]
async fn configs_pessoais_nunca_viram_candidatas_ao_pack() {
    let pack = base_pack().with_file("config/xaerominimap.txt", "zoom:1\n");
    let lab = Lab::new(&pack).await;
    let store = lab.cache.with_file_name("pessoais");
    let personal = PersonalConfigs::load(&store).unwrap();
    let paths: BTreeSet<String> = personal.paths();
    lab.baseline();
    lab.play_write(
        "options.txt",
        OPTIONS
            .replace("renderDistance:12", "renderDistance:16")
            .as_bytes(),
    );
    lab.play_write("config/xaerominimap.txt", b"zoom:3\n");
    lab.play_write(
        "config/sodium-options.json",
        SODIUM.replace('3', "4").as_bytes(),
    );

    // Sem a lista pessoal (o comportamento antigo), o options.txt viria pré-marcado.
    let old = capture_after_exit(&lab.instance, &lab.pack, "antes")
        .unwrap()
        .unwrap();
    assert!(
        old.capture
            .files
            .iter()
            .any(|file| file.group == CaptureGroup::Options)
    );

    lab.baseline();
    lab.play_write(
        "options.txt",
        OPTIONS
            .replace("renderDistance:12", "renderDistance:20")
            .as_bytes(),
    );
    lab.play_write("config/xaerominimap.txt", b"zoom:4\n");
    let outcome = capture_after_exit_with(&lab.instance, &lab.pack, "s", &paths)
        .unwrap()
        .unwrap();
    let shown: Vec<&str> = outcome
        .capture
        .files
        .iter()
        .map(|f| f.path.as_str())
        .collect();
    assert!(!shown.contains(&"options.txt"), "{shown:?}");
    assert!(!shown.contains(&"config/xaerominimap.txt"), "{shown:?}");

    // A cópia guardada acompanha o que o jogo deixou.
    personal.save_from(&lab.instance).unwrap();
    assert!(
        String::from_utf8(personal.stored("options.txt").unwrap().unwrap())
            .unwrap()
            .contains("renderDistance:20")
    );

    // A próxima cópia do pack (com o options.txt ainda nele) não toca nos pessoais nem pede
    // revisão por causa deles.
    let options = MaterializeOptions {
        on_modified: OnModified::Pause,
        personal: paths.clone(),
        ..MaterializeOptions::default()
    };
    lab.play_write("config/sodium-options.json", SODIUM.as_bytes());
    let outcome = materialize(
        &sources(&lab.cache, None),
        &lab.pack,
        &lab.instance,
        &options,
        &warden_core::NoProgress,
        &warden_core::CancellationToken::new(),
    )
    .await
    .unwrap();
    assert!(matches!(outcome, Outcome::Done(_)), "{outcome:?}");
    assert!(
        fs::read_to_string(lab.game("options.txt"))
            .unwrap()
            .contains("renderDistance:20")
    );
    assert_eq!(
        fs::read_to_string(lab.game("config/xaerominimap.txt")).unwrap(),
        "zoom:4\n"
    );
    // O manifesto esqueceu os pessoais: nem sem a lista eles são mais "do pack modificados".
    let manifest = warden_instance::Manifest::load(&lab.instance.state_dir).unwrap();
    assert!(!manifest.files.contains_key("options.txt"));
}

/// Um arquivo da instância que outro programa segura (antivírus, editor): não dá para apagá-lo ou,
/// com [`Stuck::unreadable`], nem para lê-lo. Solto no `drop`.
struct Stuck {
    #[cfg(windows)]
    _handle: fs::File,
    #[cfg(unix)]
    blocked: std::path::PathBuf,
}

#[cfg(windows)]
#[allow(clippy::unnecessary_wraps)] // Mesma assinatura da versão do Linux.
impl Stuck {
    /// Sem `FILE_SHARE_DELETE`; os outros ainda podem ler (`FILE_SHARE_READ`).
    fn undeletable(path: &Path) -> Option<Self> {
        Some(Self::open(path, 0x1))
    }

    fn unreadable(path: &Path) -> Option<Self> {
        Some(Self::open(path, 0))
    }

    fn open(path: &Path, share: u32) -> Self {
        use std::os::windows::fs::OpenOptionsExt as _;
        let handle = fs::File::options()
            .read(true)
            .share_mode(share)
            .open(path)
            .unwrap();
        Self { _handle: handle }
    }
}

/// No Linux, o mesmo efeito vem das permissões: sem escrita na pasta, ou sem leitura no arquivo.
/// `None` como root, que passa por cima delas.
#[cfg(unix)]
impl Stuck {
    fn undeletable(path: &Path) -> Option<Self> {
        let folder = path.parent().unwrap();
        let stuck = Self::block(folder, 0o555);
        let probe = folder.join("prova");
        if fs::write(&probe, b"").is_ok() {
            fs::remove_file(&probe).unwrap();
            return None;
        }
        Some(stuck)
    }

    fn unreadable(path: &Path) -> Option<Self> {
        let stuck = Self::block(path, 0o000);
        fs::read(path).is_err().then_some(stuck)
    }

    fn block(path: &Path, mode: u32) -> Self {
        Self::set_mode(path, mode);
        Self {
            blocked: path.to_owned(),
        }
    }

    fn set_mode(path: &Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }
}

#[cfg(unix)]
impl Drop for Stuck {
    fn drop(&mut self) {
        Self::set_mode(&self.blocked, 0o755);
    }
}

const STUCK: &str = "config/Pasta com espaço/ação-client.toml";

/// instance-3: a config só reformatada que não pôde ser apagada não impede gravar a captura nem
/// devolver as outras.
#[tokio::test]
async fn config_presa_nao_faz_a_captura_se_perder() {
    let lab = Lab::new(&base_pack()).await;
    lab.baseline();
    lab.play_write(STUCK, FORGE.replace('\n', "\r\n").as_bytes());
    lab.play_write(
        "config/sodium-options.json",
        SODIUM.replace('\n', "").as_bytes(),
    );
    lab.play_write("kubejs/server_scripts/receitas.js", b"// mudou\n");
    let Some(stuck) = Stuck::undeletable(&lab.game(STUCK)) else {
        return;
    };
    let outcome = capture_after_exit(&lab.instance, &lab.pack, "sessao-1")
        .unwrap()
        .unwrap();
    assert_eq!(outcome.restored, ["config/sodium-options.json"]);
    assert_eq!(outcome.capture.reformatted, 2);
    let saved = load_capture(&lab.instance.state_dir).unwrap();
    assert_eq!(saved.as_ref(), Some(&outcome.capture));
    assert_eq!(
        paths(&outcome.capture),
        [(
            "kubejs/server_scripts/receitas.js",
            CaptureGroup::PackConfig
        )]
    );
    drop(stuck);
    assert!(lab.game(STUCK).is_file());
}

/// instance-3: "Descartar" com um arquivo preso devolve os outros e marca a captura.
#[tokio::test]
async fn descartar_com_config_presa_devolve_as_outras() {
    let lab = Lab::new(&base_pack()).await;
    lab.baseline();
    lab.play_write(STUCK, FORGE.replace("64", "128").as_bytes());
    lab.play_write(
        "config/sodium-options.json",
        SODIUM.replace("DEFAULT", "FANCY").as_bytes(),
    );
    lab.capture();
    let Some(stuck) = Stuck::undeletable(&lab.game(STUCK)) else {
        return;
    };
    let restored = discard(&lab.instance, &lab.pack, "sessao-1").unwrap();
    assert_eq!(restored, ["config/sodium-options.json"]);
    let saved = load_capture(&lab.instance.state_dir).unwrap().unwrap();
    assert_eq!(saved.status, CaptureStatus::Discarded);
    drop(stuck);
    // A que ficou é protegida: a próxima cópia do pack pergunta antes de substituí-la.
    assert!(lab.materialize_needs_review().await);
}

/// instance-3: o pack já foi gravado; um arquivo preso na instância não faz "Trazer" falhar nem
/// deixa a captura pendente.
#[tokio::test]
async fn trazer_com_config_presa_marca_a_captura_como_resolvida() {
    for hold in [Stuck::undeletable, Stuck::unreadable] {
        let pack = base_pack();
        let lab = Lab::new(&pack).await;
        lab.baseline();
        lab.play_write(STUCK, FORGE.replace("64", "128").as_bytes());
        lab.play_write(
            "config/sodium-options.json",
            SODIUM.replace("DEFAULT", "FANCY").as_bytes(),
        );
        lab.play_write("kubejs/server_scripts/receitas.js", b"// mudou\n");
        lab.capture();
        let request = take_all(&lab, &["kubejs/server_scripts/receitas.js"]);
        let plan = plan_apply(&lab.instance, &lab.pack, &request).unwrap();
        lab.write_plan(&pack, &plan);
        let Some(stuck) = hold(&lab.game(STUCK)) else {
            return;
        };
        let restored = finish_apply(&lab.instance, &lab.pack, "sessao-1", &plan).unwrap();
        drop(stuck);
        assert_eq!(restored, ["config/sodium-options.json"]);
        let saved = load_capture(&lab.instance.state_dir).unwrap().unwrap();
        assert_eq!(saved.status, CaptureStatus::Applied { count: 1 });
    }
}

/// O pedido de trazer a versão do jogo dos arquivos dados.
fn take_all(lab: &Lab, files: &[&str]) -> CaptureApplyRequest {
    let view = capture_view(&lab.instance, &lab.pack).unwrap().unwrap();
    let files = files
        .iter()
        .map(|path| {
            let shown = view.files.iter().find(|file| file.file.path == *path);
            CaptureDecision {
                path: (*path).to_owned(),
                resolution: CaptureResolution::Take,
                expected_pack_sha256: shown.expect("na captura").pack_sha256.clone(),
            }
        })
        .collect();
    CaptureApplyRequest {
        session_id: "sessao-1".into(),
        files,
        option_keys: Vec::new(),
        expected_options_sha256: None,
    }
}

const SHADER: &str = "shaderpacks/BSL v8.zip.txt";
/// Como o Iris e o `OptiFine` gravam: chave=valor, com a data num comentário.
const SHADER_SETTINGS: &str = "#Tue Dec 01 10:00:00 BRT 2026\nSHADOW=1\nBLOOM=true\n";

/// instance-10: os ajustes de um shader que vieram do pack aparecem como config do pack, com a
/// diferença por valor, e descartar os devolve ao pack.
#[tokio::test]
async fn ajustes_de_shader_do_pack_aparecem_e_descartar_os_devolve() {
    let lab = Lab::new(&base_pack().with_file(SHADER, SHADER_SETTINGS)).await;
    lab.baseline();
    lab.play_write(
        SHADER,
        b"#Fri Dec 25 20:00:00 BRT 2026\nSHADOW=3\nBLOOM=true\n",
    );
    let capture = lab.capture();
    assert_eq!(paths(&capture), [(SHADER, CaptureGroup::PackConfig)]);
    let file = &capture.files[0];
    assert!(file.selected && file.text);
    assert_eq!(file.pack_path.as_deref(), Some(SHADER));
    assert_eq!(file.values.len(), 1);
    assert_eq!(file.values[0].key, "SHADOW");
    assert_eq!(file.values[0].before.as_deref(), Some("\"1\""));
    assert_eq!(file.values[0].after.as_deref(), Some("\"3\""));
    assert!(capture.needs_review());
    assert!(lab.materialize_needs_review().await);
    let restored = discard(&lab.instance, &lab.pack, "sessao-1").unwrap();
    assert_eq!(restored, [SHADER]);
    assert!(!lab.materialize_needs_review().await);
}

/// instance-10: o jogo regrava o arquivo com outra data e outra ordem; os valores são os mesmos.
#[tokio::test]
async fn ajustes_de_shader_so_com_a_data_nova_nao_aparecem() {
    let lab = Lab::new(&base_pack().with_file(SHADER, SHADER_SETTINGS)).await;
    lab.baseline();
    lab.play_write(
        SHADER,
        b"#Fri Dec 25 20:00:00 BRT 2026\nBLOOM=true\nSHADOW=1\n",
    );
    let capture = lab.capture();
    assert!(capture.files.is_empty(), "{:?}", paths(&capture));
    assert_eq!(capture.reformatted, 1);
    assert!(!lab.materialize_needs_review().await);
}

/// instance-10: os ajustes de um shader novo são um arquivo criado no jogo; o shader em si e o
/// que está dentro dele continuam como item que nunca é copiado.
#[tokio::test]
async fn ajustes_de_shader_novos_sao_arquivo_gerado() {
    let lab = Lab::new(&base_pack()).await;
    lab.baseline();
    lab.play_write("shaderpacks/Novo.zip", b"PK\x03\x04zip");
    lab.play_write("shaderpacks/Novo.zip.txt", b"SHADOW=2\n");
    lab.play_write("shaderpacks/Pasta/leia-me.txt", b"oi\n");
    lab.play_write("resourcepacks/notas.txt", b"oi\n");
    let capture = lab.capture();
    assert_eq!(
        paths(&capture),
        [
            ("resourcepacks/notas.txt", CaptureGroup::Resource),
            ("shaderpacks/Novo.zip", CaptureGroup::Resource),
            ("shaderpacks/Pasta", CaptureGroup::Resource),
            ("shaderpacks/Novo.zip.txt", CaptureGroup::Generated),
        ]
    );
    assert!(!capture.files[3].selected && capture.files[3].text);
}

/// instance-10: o pack e o jogo mudaram chaves diferentes dos ajustes: dá para juntar.
#[tokio::test]
async fn ajustes_de_shader_mudados_dos_dois_lados_podem_ser_juntados() {
    let lab = Lab::new(&base_pack().with_file(SHADER, SHADER_SETTINGS)).await;
    lab.baseline();
    lab.play_write(SHADER, b"#outra data\nSHADOW=3\nBLOOM=true\n");
    let edited = SHADER_SETTINGS.replace("BLOOM=true", "BLOOM=false");
    fs::write(lab.pack.join(SHADER), &edited).unwrap();
    lab.capture();
    let view = capture_view(&lab.instance, &lab.pack).unwrap().unwrap();
    let conflict = view.files[0].conflict.clone().expect("conflito");
    assert!(conflict.mergeable);
    assert_eq!(conflict.pack_values[0].key, "BLOOM");
    let mut request = take_all(&lab, &[SHADER]);
    request.files[0].resolution = CaptureResolution::Merge;
    let plan = plan_apply(&lab.instance, &lab.pack, &request).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&plan.writes[SHADER]),
        edited.replace("SHADOW=1", "SHADOW=3")
    );
}

/// instance-11: dois itens com o mesmo destino no pack e conteúdos diferentes não podem ir juntos:
/// um apagaria o outro sem ninguém saber.
#[tokio::test]
async fn mesmo_destino_com_conteudos_diferentes_e_recusado() {
    const A: &str = "saves/A/serverconfig/x.toml";
    const B: &str = "saves/B/serverconfig/x.toml";
    const TARGET: &str = "defaultconfigs/x.toml";
    let lab = Lab::new(&base_pack().with_file(TARGET, "a = 0\n")).await;
    lab.baseline();
    lab.play_write(A, b"a = 1\n");
    lab.play_write(B, b"a = 2\n");
    // O jogo também apagou a config do pack: apagar e gravar o mesmo arquivo não combinam.
    fs::remove_file(lab.game(TARGET)).unwrap();
    lab.capture();
    for (first, second) in [(A, B), (TARGET, A), (A, TARGET)] {
        let request = take_all(&lab, &[first, second]);
        let error = plan_apply(&lab.instance, &lab.pack, &request).unwrap_err();
        assert!(
            matches!(&error, CaptureError::InvalidItem { path } if path == second),
            "{first} e {second}: {error:?}"
        );
    }
    // "Manter a do pack" não ocupa o destino.
    let mut request = take_all(&lab, &[A, B]);
    request.files[0].resolution = CaptureResolution::KeepPack;
    let plan = plan_apply(&lab.instance, &lab.pack, &request).unwrap();
    assert_eq!(plan.count, 1);
    assert_eq!(plan.writes[TARGET], b"a = 2\n");
}

/// instance-11: com o mesmo conteúdo nos dois mundos não há o que perder; conta uma mudança só.
#[tokio::test]
async fn mesmo_destino_com_o_mesmo_conteudo_conta_uma_vez() {
    let lab = Lab::new(&base_pack()).await;
    lab.baseline();
    let worlds = ["saves/A/serverconfig/x.toml", "saves/B/serverconfig/x.toml"];
    for path in worlds {
        lab.play_write(path, b"a = 1\n");
    }
    lab.capture();
    let plan = plan_apply(&lab.instance, &lab.pack, &take_all(&lab, &worlds)).unwrap();
    assert_eq!(plan.count, 1);
    assert_eq!(
        plan.writes,
        BTreeMap::from([("defaultconfigs/x.toml".to_owned(), b"a = 1\n".to_vec())])
    );
}

/// pa-25: um arquivo que nem dá para ler quando o jogo fecha não faz a lista se perder: fica de
/// fora, com o caminho anotado, e "Descartar" não mexe nele.
#[tokio::test]
async fn arquivo_ilegivel_fica_de_fora_e_o_resto_da_lista_aparece() {
    const JAR: &str = "mods/preso.jar";
    let lab = Lab::new(&base_pack()).await;
    lab.baseline();
    lab.play_write(STUCK, FORGE.replace("64", "128").as_bytes());
    // Os que não são texto são lidos por outro caminho (só o SHA-256).
    lab.play_write(JAR, b"jar");
    lab.play_write(
        "config/sodium-options.json",
        SODIUM.replace("DEFAULT", "FANCY").as_bytes(),
    );
    let (Some(config), Some(jar)) = (
        Stuck::unreadable(&lab.game(STUCK)),
        Stuck::unreadable(&lab.game(JAR)),
    ) else {
        return;
    };
    let capture = lab.capture();
    assert_eq!(
        paths(&capture),
        [("config/sodium-options.json", CaptureGroup::PackConfig)]
    );
    assert_eq!(capture.unreadable, [STUCK, JAR]);
    assert_eq!(
        load_capture(&lab.instance.state_dir).unwrap().as_ref(),
        Some(&capture)
    );
    let view = capture_view(&lab.instance, &lab.pack).unwrap().unwrap();
    assert_eq!(view.unreadable, [STUCK, JAR]);
    drop((config, jar));
    let restored = discard(&lab.instance, &lab.pack, "sessao-1").unwrap();
    assert_eq!(restored, ["config/sodium-options.json"]);
    assert!(lab.game(STUCK).is_file());
    // O que ficou é protegido: a próxima cópia do pack pergunta antes de substituí-lo.
    assert!(lab.materialize_needs_review().await);
}

/// pa-25: uma config pessoal (ADR-0067) nunca aparece na captura, nem como arquivo que não pôde
/// ser lido.
#[tokio::test]
async fn config_pessoal_ilegivel_nao_e_anunciada() {
    let lab = Lab::new(&base_pack()).await;
    lab.baseline();
    lab.play_write("options.txt", b"renderDistance:20\n");
    let Some(stuck) = Stuck::unreadable(&lab.game("options.txt")) else {
        return;
    };
    let personal = BTreeSet::from(["options.txt".to_owned()]);
    let outcome = capture_after_exit_with(&lab.instance, &lab.pack, "sessao-1", &personal)
        .unwrap()
        .unwrap();
    drop(stuck);
    assert!(outcome.capture.files.is_empty());
    assert!(outcome.capture.unreadable.is_empty());
}

/// pa-25: "Trazer" também não mexe no arquivo que não pôde ser lido, nem quando grava no pack um
/// arquivo de mesmo nome (a config de um mundo, que vai para `defaultconfigs/`).
#[tokio::test]
async fn trazer_nao_apaga_o_arquivo_que_nao_pode_ser_lido() {
    const WORLD: &str = "saves/Mundo/serverconfig/x.toml";
    const TARGET: &str = "defaultconfigs/x.toml";
    let pack = base_pack();
    let lab = Lab::new(&pack).await;
    lab.baseline();
    lab.play_write(WORLD, b"a = 1\n");
    lab.play_write(TARGET, b"a = 2\n");
    let Some(stuck) = Stuck::unreadable(&lab.game(TARGET)) else {
        return;
    };
    lab.capture();
    drop(stuck);
    let plan = plan_apply(&lab.instance, &lab.pack, &take_all(&lab, &[WORLD])).unwrap();
    lab.write_plan(&pack, &plan);
    let restored = finish_apply(&lab.instance, &lab.pack, "sessao-1", &plan).unwrap();
    assert!(restored.is_empty(), "{restored:?}");
    assert_eq!(fs::read(lab.game(TARGET)).unwrap(), b"a = 2\n");
}

/// pa-25: a captura gravada pela 1.1.3, sem a lista de ilegíveis, continua abrindo.
#[tokio::test]
async fn captura_gravada_sem_a_lista_de_ilegiveis_ainda_abre() {
    let lab = Lab::new(&base_pack()).await;
    lab.baseline();
    lab.play_write("kubejs/server_scripts/receitas.js", b"// mudou\n");
    let capture = lab.capture();
    let file = lab.instance.state_dir.join("baseline/capture.json");
    let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert!(json.as_object_mut().unwrap().remove("unreadable").is_some());
    fs::write(&file, serde_json::to_vec(&json).unwrap()).unwrap();
    assert_eq!(
        load_capture(&lab.instance.state_dir).unwrap(),
        Some(capture)
    );
}

/// O jogo criou `config/x.toml` e `config/so-no-jogo.toml`, e o pack ganhou outro `config/x.toml`.
async fn created_on_both_sides() -> (Lab, TestPack) {
    let lab = Lab::new(&base_pack()).await;
    lab.baseline();
    lab.play_write(CREATED, b"a = 2\n");
    lab.play_write("config/so-no-jogo.toml", b"a = 2\n");
    lab.play_write("kubejs/server_scripts/receitas.js", b"// mudou\n");
    let pack = base_pack().with_file(CREATED, "a = 5\n");
    pack.write_to(&lab.pack, "http://127.0.0.1:1");
    lab.capture();
    (lab, pack)
}

const CREATED: &str = "config/x.toml";

/// A próxima cópia do pack não pergunta, e a instância fica com a versão do pack.
async fn assert_pack_version_kept(lab: &Lab) {
    assert!(!lab.materialize_needs_review().await);
    assert_eq!(fs::read(lab.game(CREATED)).unwrap(), b"a = 5\n");
    // O que só existe na instância fica como o jogo deixou.
    assert_eq!(
        fs::read(lab.game("config/so-no-jogo.toml")).unwrap(),
        b"a = 2\n"
    );
}

/// pa-26: "Manter a do pack" num arquivo que o jogo criou vale no teste seguinte. A tela não manda
/// a decisão no pedido (só o que vai para o pack); quem manda recebe o mesmo.
#[tokio::test]
async fn manter_a_do_pack_num_arquivo_criado_pelo_jogo_nao_pergunta_de_novo() {
    for explicit in [false, true] {
        let (lab, pack) = created_on_both_sides().await;
        let mut request = take_all(&lab, &["kubejs/server_scripts/receitas.js"]);
        if explicit {
            let mut keep = take_all(&lab, &[CREATED]).files.remove(0);
            keep.resolution = CaptureResolution::KeepPack;
            request.files.push(keep);
        }
        let plan = plan_apply(&lab.instance, &lab.pack, &request).unwrap();
        assert_eq!(plan.count, 1);
        lab.write_plan(&pack, &plan);
        let restored = finish_apply(&lab.instance, &lab.pack, "sessao-1", &plan).unwrap();
        assert_eq!(restored, [CREATED]);
        assert_pack_version_kept(&lab).await;
    }
}

/// pa-26: "Descartar tudo" também: com só esse arquivo na lista, é o único botão que serve.
#[tokio::test]
async fn descartar_fica_com_a_do_pack_no_arquivo_criado_pelo_jogo() {
    let (lab, _) = created_on_both_sides().await;
    let mut restored = discard(&lab.instance, &lab.pack, "sessao-1").unwrap();
    restored.sort();
    assert_eq!(restored, [CREATED, "kubejs/server_scripts/receitas.js"]);
    assert_pack_version_kept(&lab).await;
}

/// pa-26: o arquivo está na pasta do pack, mas fora do índice (como o "Excluir do pack" deixa): a
/// cópia do pack não o traria de volta, então o da instância não é apagado.
#[tokio::test]
async fn arquivo_do_pack_fora_do_indice_nao_apaga_o_criado_pelo_jogo() {
    for take_another in [false, true] {
        let pack = base_pack();
        let lab = Lab::new(&pack).await;
        lab.baseline();
        lab.play_write(CREATED, b"a = 2\n");
        lab.play_write("kubejs/server_scripts/receitas.js", b"// mudou\n");
        lab.capture();
        let out_of_index = || fs::write(lab.pack.join(CREATED), "a = 5\n").unwrap();
        out_of_index();
        let restored = if take_another {
            let request = take_all(&lab, &["kubejs/server_scripts/receitas.js"]);
            let plan = plan_apply(&lab.instance, &lab.pack, &request).unwrap();
            lab.write_plan(&pack, &plan);
            out_of_index();
            finish_apply(&lab.instance, &lab.pack, "sessao-1", &plan).unwrap()
        } else {
            discard(&lab.instance, &lab.pack, "sessao-1").unwrap()
        };
        assert!(!restored.contains(&CREATED.to_owned()), "{restored:?}");
        assert!(!lab.materialize_needs_review().await);
        assert_eq!(fs::read(lab.game(CREATED)).unwrap(), b"a = 2\n");
    }
}

/// pa-26: com o índice ilegível não dá para saber se o arquivo voltaria: ele fica.
#[tokio::test]
async fn indice_ilegivel_nao_apaga_o_arquivo_criado_pelo_jogo() {
    let (lab, _) = created_on_both_sides().await;
    fs::write(lab.pack.join("index.toml"), "isto não é um índice").unwrap();
    let restored = discard(&lab.instance, &lab.pack, "sessao-1").unwrap();
    assert!(!restored.contains(&CREATED.to_owned()), "{restored:?}");
    assert_eq!(fs::read(lab.game(CREATED)).unwrap(), b"a = 2\n");
}

/// pa-26: com `alias`, o arquivo do pack tem outro nome; é ele que vale no destino.
#[tokio::test]
async fn descartar_fica_com_a_do_pack_no_destino_de_um_alias() {
    const SOURCE: &str = "modelos/x.toml";
    let lab = Lab::new(&base_pack()).await;
    lab.baseline();
    lab.play_write(CREATED, b"a = 2\n");
    base_pack()
        .with_file(SOURCE, "a = 5\n")
        .write_to(&lab.pack, "http://127.0.0.1:1");
    lab.set_alias(SOURCE, CREATED);
    lab.capture();
    let restored = discard(&lab.instance, &lab.pack, "sessao-1").unwrap();
    assert_eq!(restored, [CREATED]);
    assert!(!lab.materialize_needs_review().await);
    assert_eq!(fs::read(lab.game(CREATED)).unwrap(), b"a = 5\n");
}

/// pa-28: a config saiu do pack sem sair do manifesto (marcada e desmarcada como pessoal na versão
/// 1.1.2). Não há versão do pack para onde voltar: nem "Descartar" nem "Trazer" outra a apagam.
#[tokio::test]
async fn config_que_o_pack_nao_tem_mais_nao_e_apagada_da_instancia() {
    const GONE: &str = "config/sodium-options.json";
    const SCRIPT: &str = "kubejs/server_scripts/receitas.js";
    for take_another in [false, true] {
        let mut pack = base_pack();
        let lab = Lab::new(&pack).await;
        lab.baseline();
        let played = SODIUM.replace("DEFAULT", "FANCY");
        lab.play_write(GONE, played.as_bytes());
        lab.play_write(SCRIPT, b"// mudou\n");
        lab.capture();
        pack.files.remove(GONE).unwrap();
        fs::remove_file(lab.pack.join(GONE)).unwrap();
        pack.write_to(&lab.pack, "http://127.0.0.1:1");
        assert!(
            Manifest::load(&lab.instance.state_dir)
                .unwrap()
                .files
                .contains_key(GONE)
        );

        let restored = if take_another {
            let plan = plan_apply(&lab.instance, &lab.pack, &take_all(&lab, &[SCRIPT])).unwrap();
            lab.write_plan(&pack, &plan);
            finish_apply(&lab.instance, &lab.pack, "sessao-1", &plan).unwrap()
        } else {
            discard(&lab.instance, &lab.pack, "sessao-1").unwrap()
        };
        assert!(!restored.contains(&GONE.to_owned()), "{restored:?}");
        // A outra config do pack segue a regra de sempre.
        assert_eq!(restored.contains(&SCRIPT.to_owned()), !take_another);
        assert_eq!(fs::read_to_string(lab.game(GONE)).unwrap(), played);
    }
}
