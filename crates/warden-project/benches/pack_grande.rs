//! Metas da SPEC §8 que passam pela `warden-project` (A-04), com o pack grande gerado (300 mods
//! e 500 configs):
//!
//! - **Meus packs com 50 packs** (CA-T02-01: a lista em < 1 s): o `Registry::list` que o comando
//!   `packs_list` chama, com 50 packs versionados no git como o Warden os cria: 45 pequenos e 5
//!   grandes, metade com uma versão salva e alterações por salvar, metade só com o ponto inicial
//!   (pack importado ou criado e nunca salvo).
//! - **Meus packs com commits feitos por fora** (sem meta própria na SPEC; referência: < 1 s): a
//!   linha de um pack grande com um commit do git depois da última versão, ao lado do mesmo pack
//!   com a última versão no último commit.
//! - **Linha de um pack nunca salvo** (sem meta própria na SPEC; referência: < 1 s): o
//!   `Registry::row` que o comando `pack_get` chama, com 500 mods e 1.000 configs sem versão
//!   salva: todos os arquivos contam como alterados.
//! - **Abrir um pack de 300 mods (com cache)** (< 1 s até a lista visível): o inventário que a
//!   lista de Mods mostra, com o cache do Modrinth já preenchido (o endereço da API não
//!   responde: nada vem da rede).
//! - **Lista da seção Configs** (sem meta própria na SPEC; referência: a de abrir o pack, < 1 s):
//!   o `config_places::overview` que o comando `config_overview` chama, com 1.000 configs no pack
//!   e na instância de teste, metade diferente. É relida a cada config gravada.
//! - **Ler o texto das configs** (sem meta própria na SPEC; referência: < 1 s): o `read_texts` que
//!   a busca da IA nas configs usa, com 1.000 configs, ao lado de um `read_file` por arquivo, que
//!   monta as regras do pack a cada um.
//! - **Atualizar índice** (300 mods + 500 configs, < 5 s): `packwiz refresh` pelo sidecar, com
//!   uma config alterada antes de cada vez. Sem o sidecar compilado (`cargo xtask setup`), essa
//!   medida é pulada com aviso.
//! - **Cópia do pack para o link da CurseForge** (sem meta própria na SPEC; referência: < 1 s): o
//!   que o `curseforge add` lê (`Staging::for_add`) ao lado da cópia inteira, que a conformidade
//!   ainda usa.
//! - **Ler 100 jars arrastados** (sem meta própria na SPEC; referência: < 1 s): o que o Warden
//!   confere de cada arquivo antes de Adicionar, com o pack lido uma vez só (`PackContents`).
//!
//! `cargo bench -p warden-project` (o resumo com mediana e pior caso sai no `stderr`).

#![allow(
    missing_docs,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::print_stderr
)]

#[path = "../../warden-packwiz/benches/comum/medida.rs"]
mod medida;
#[path = "../../warden-packwiz/benches/comum/pack_grande.rs"]
mod pack_grande;

use std::collections::BTreeSet;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use criterion::{Criterion, criterion_group, criterion_main};
use warden_core::{CancellationToken, PackId};
use warden_http::{HttpClient, HttpConfig};
use warden_modrinth::{MetadataCache, ModrinthClient, Project, Version};
use warden_packwiz_cli::{Packwiz, RunContext, Staging};
use warden_project::add::local::{FileFacts, PackContents};
use warden_project::configs::{ConfigOrigin, list_files, read_file, read_texts};
use warden_project::registry::{PackRecord, Registry};
use warden_versioning::{Identity, InitialPoint, Moment, PackRepo, SaveVersion};

/// Quantos packs a lista de Meus packs tem (CA-T02-01).
const PACKS: usize = 50;
/// Quantos deles são grandes (300 mods e 500 configs).
const GRANDES: usize = 5;
/// Quantas configs a lista da seção Configs compara (nos dois lados).
const CONFIGS_COMPARADAS: usize = 1000;
/// Quantos jars são arrastados de uma vez para Adicionar.
const JARS_ARRASTADOS: usize = 100;

/// Um pack pequeno: 10 mods e 20 configs.
fn pequeno() -> pack_grande::Opcoes {
    pack_grande::Opcoes {
        mods: 10,
        configs: 20,
        ..pack_grande::Opcoes::default()
    }
}

/// Versiona o pack como o Warden: `.gitignore`, ponto inicial e, se `salvar`, uma config nova
/// salva como versão 1.0.0 seguida de alterações ainda não salvas (uma config e um mod novo).
fn versionar(raiz: &Path, salvar: bool) {
    fs::write(raiz.join(".gitignore"), ".warden/cache/\n").unwrap();
    fs::write(raiz.join(".gitattributes"), "* -text\n").unwrap();
    let identity = Identity::for_pack("Warden", None);
    let repo = PackRepo::init(raiz, InitialPoint::Created, &identity, Moment::now_utc()).unwrap();
    if salvar {
        // Uma versão precisa de alteração depois do ponto inicial, como no app.
        fs::write(raiz.join("config/salva.toml"), "valor = 1\n").unwrap();
        repo.save_version(&SaveVersion {
            version: "1.0.0",
            tag_message: "Primeira versão",
            identity: &identity,
            when: Moment::now_utc(),
            mark_final: false,
        })
        .unwrap();
        fs::write(raiz.join("config/alterada.toml"), "valor = 2\n").unwrap();
        fs::write(
            raiz.join("mods/novo.pw.toml"),
            "name = \"Novo\"\nfilename = \"novo.jar\"\nside = \"both\"\n\n[download]\n\
             url = \"https://example.com/novo.jar\"\nhash-format = \"sha1\"\nhash = \"00\"\n",
        )
        .unwrap();
    }
}

fn registro_com_50_packs(dir: &Path) -> Registry {
    let registry = Registry::open(dir.join("packs.json")).unwrap();
    for n in 0..PACKS {
        let raiz = dir.join(format!("pack-{n:02}"));
        let opcoes = if n < GRANDES {
            pack_grande::Opcoes::default()
        } else {
            pequeno()
        };
        pack_grande::gerar(&raiz, &opcoes);
        versionar(&raiz, n % 2 == 0);
        registry
            .insert(PackRecord {
                id: PackId::new(),
                name: format!("Pack {n}"),
                path: raiz,
                last_test: None,
                extra: std::collections::BTreeMap::default(),
            })
            .unwrap();
    }
    registry
}

fn meus_packs(c: &mut Criterion) {
    let dir = tempfile::tempdir().unwrap();
    let registry = registro_com_50_packs(dir.path());
    let rows = registry.list();
    assert_eq!(rows.len(), PACKS);
    assert!(rows.iter().all(|row| row.minecraft.is_some()));
    assert!(rows.iter().any(|row| row.unsaved_files > 0));

    medida::resumir(
        "Meus packs: lista com 50 packs (5 grandes, git)",
        Duration::from_secs(1),
        || (),
        |()| registry.list(),
    );
    let mut grupo = c.benchmark_group("meus-packs");
    grupo.sample_size(10);
    grupo.bench_function("lista com 50 packs (5 grandes, git)", |b| {
        b.iter(|| registry.list());
    });
    grupo.finish();
}

/// Commit de tudo o que está na pasta, feito com o git por fora do Warden (sem tag de versão).
fn commit_por_fora(raiz: &Path) {
    let git = git2::Repository::open(raiz).unwrap();
    let mut index = git.index().unwrap();
    index
        .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
        .unwrap();
    index.write().unwrap();
    let tree = git.find_tree(index.write_tree().unwrap()).unwrap();
    let quem = git2::Signature::now("Outra Pessoa", "outra@example.com").unwrap();
    let pai = git.head().unwrap().peel_to_commit().unwrap();
    git.commit(Some("HEAD"), &quem, &quem, "por fora", &tree, &[&pai])
        .unwrap();
}

fn meus_packs_com_commit_por_fora(c: &mut Criterion) {
    let dir = tempfile::tempdir().unwrap();
    let mut grupo = c.benchmark_group("meus-packs-commit-por-fora");
    grupo.sample_size(10);
    for (nome, por_fora) in [
        ("um pack grande, versão no último commit", false),
        ("um pack grande, commit por fora depois da versão", true),
    ] {
        let raiz = dir.path().join(format!("pack-{por_fora}"));
        pack_grande::gerar(&raiz, &pack_grande::Opcoes::default());
        versionar(&raiz, true);
        if por_fora {
            commit_por_fora(&raiz);
        }
        let registry = Registry::open(dir.path().join(format!("{por_fora}.json"))).unwrap();
        registry
            .insert(PackRecord {
                id: PackId::new(),
                name: "Pack".to_owned(),
                path: raiz,
                last_test: None,
                extra: std::collections::BTreeMap::default(),
            })
            .unwrap();
        // A config alterada e o mod novo contam nos dois casos, com ou sem o commit.
        assert_eq!(registry.list()[0].unsaved_files, 2);
        medida::resumir(
            &format!("Meus packs: {nome}"),
            Duration::from_secs(1),
            || (),
            |()| registry.list(),
        );
        grupo.bench_function(nome, |b| b.iter(|| registry.list()));
    }
    grupo.finish();
}

/// A linha de um pack importado e nunca salvo: a data de cada arquivo é lida.
fn linha_de_pack_nunca_salvo(_: &mut Criterion) {
    let dir = tempfile::tempdir().unwrap();
    let raiz = dir.path().join("pack");
    let opcoes = pack_grande::Opcoes {
        mods: 500,
        configs: 1000,
        ..pack_grande::Opcoes::default()
    };
    pack_grande::gerar(&raiz, &opcoes);
    versionar(&raiz, false);
    let registry = Registry::open(dir.path().join("packs.json")).unwrap();
    let id = PackId::new();
    registry
        .insert(PackRecord {
            id,
            name: "Nunca salvo".to_owned(),
            path: raiz,
            last_test: None,
            extra: std::collections::BTreeMap::default(),
        })
        .unwrap();
    assert!(registry.row(id).unwrap().unsaved_files >= 1500);

    medida::resumir(
        "Meus packs: linha de um pack nunca salvo (500 mods, 1.000 configs)",
        Duration::from_secs(1),
        || (),
        |()| registry.row(id).unwrap(),
    );
}

/// Cliente do Modrinth com o cache preenchido para os mods do pack e um endereço que não
/// responde (porta fechada): tudo o que a lista mostra vem do cache.
fn modrinth_com_cache(
    runtime: &tokio::runtime::Runtime,
    pack: &pack_grande::PackGerado,
) -> ModrinthClient {
    let cache = MetadataCache::open(&pack.raiz.join("..").join("metadata.sqlite")).unwrap();
    let projetos: Vec<(Project, String)> = pack
        .mods
        .iter()
        .map(|m| {
            let json = serde_json::json!({
                "id": m.projeto, "slug": m.id, "project_type": "mod",
                "title": format!("Mod {}", m.id),
                "description": "Um mod de bancada para medir a lista.",
                "status": "approved", "updated": "2026-10-01T00:00:00Z",
                "game_versions": [pack_grande::MINECRAFT], "loaders": ["fabric"],
                "client_side": "required", "server_side": "required",
                "icon_url": format!("https://cdn.modrinth.com/data/{}/icon.png", m.projeto),
            })
            .to_string();
            (serde_json::from_str(&json).unwrap(), json)
        })
        .collect();
    let versoes: Vec<(Version, String)> = pack
        .mods
        .iter()
        .enumerate()
        .map(|(n, m)| {
            let json = serde_json::json!({
                "id": format!("Wv{n:06}"), "project_id": m.projeto,
                "version_number": format!("1.0.{n}"), "version_type": "release",
                "game_versions": [pack_grande::MINECRAFT], "loaders": ["fabric"],
            })
            .to_string();
            (serde_json::from_str(&json).unwrap(), json)
        })
        .collect();
    runtime.block_on(async {
        cache.put_projects(projetos).await.unwrap();
        cache.put_versions(versoes, true).await.unwrap();
    });
    let http = HttpClient::new(HttpConfig::for_version("0.0.0")).unwrap();
    ModrinthClient::with_base_url(http, "http://127.0.0.1:9/v2/", Some(cache)).unwrap()
}

fn abrir_pack(c: &mut Criterion) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let pack = pack_grande::gerar(&dir.path().join("pack"), &pack_grande::Opcoes::default());
    let client = modrinth_com_cache(&runtime, &pack);
    let inventario = runtime
        .block_on(warden_project::inventory::inventory(
            &pack.raiz,
            Some(&client),
        ))
        .unwrap();
    assert_eq!(inventario.items.len(), pack_grande::MODS);
    assert!(inventario.items.iter().all(|item| item.icon_url.is_some()));
    assert_eq!(client.request_count(), 0, "a lista foi à rede");

    medida::resumir(
        "abrir um pack de 300 mods (com cache): inventário",
        Duration::from_secs(1),
        || (),
        |()| {
            runtime
                .block_on(warden_project::inventory::inventory(
                    &pack.raiz,
                    Some(&client),
                ))
                .unwrap()
        },
    );
    let mut grupo = c.benchmark_group("abrir-pack");
    grupo.sample_size(20);
    grupo.bench_function("inventário de 300 mods (com cache)", |b| {
        b.iter(|| {
            runtime
                .block_on(warden_project::inventory::inventory(
                    &pack.raiz,
                    Some(&client),
                ))
                .unwrap()
        });
    });
    grupo.finish();
}

/// A config como o teste a deixaria: o primeiro `true`/`false` trocado; sem nenhum, uma linha em
/// branco a mais (só formatação, mas a comparação lê o arquivo inteiro do mesmo jeito).
fn alterada(mut bytes: Vec<u8>) -> Vec<u8> {
    for (de, para) in [("true", "false"), ("false", "true")] {
        let achado = bytes
            .windows(de.len())
            .position(|trecho| trecho == de.as_bytes());
        if let Some(inicio) = achado {
            bytes.splice(inicio..inicio + de.len(), para.bytes());
            return bytes;
        }
    }
    bytes.push(b'\n');
    bytes
}

fn lista_de_configs(c: &mut Criterion) {
    let dir = tempfile::tempdir().unwrap();
    let opcoes = pack_grande::Opcoes {
        mods: 0,
        configs: CONFIGS_COMPARADAS,
        ..pack_grande::Opcoes::default()
    };
    let pack = pack_grande::gerar(&dir.path().join("pack"), &opcoes);
    let jogo = dir.path().join("minecraft");
    for (n, config) in pack.configs.iter().enumerate() {
        let bytes = fs::read(pack.raiz.join(config)).unwrap();
        let destino = jogo.join(config);
        fs::create_dir_all(destino.parent().unwrap()).unwrap();
        fs::write(destino, if n % 2 == 0 { alterada(bytes) } else { bytes }).unwrap();
    }
    let pessoais = BTreeSet::new();
    let listar = || warden_project::config_places::overview(&pack.raiz, &jogo, &pessoais).unwrap();
    let lista = listar();
    assert_eq!(lista.files.len(), CONFIGS_COMPARADAS);
    assert!(lista.files.iter().all(|file| file.in_pack && file.in_test));
    let diferentes = lista.files.iter().filter(|file| file.differs).count();
    assert!(
        diferentes > CONFIGS_COMPARADAS / 4 && diferentes <= CONFIGS_COMPARADAS / 2,
        "{diferentes} diferentes"
    );

    medida::resumir(
        "lista da seção Configs (1.000 configs nos dois lados, metade diferente)",
        Duration::from_secs(1),
        || (),
        |()| listar(),
    );
    let mut grupo = c.benchmark_group("lista-de-configs");
    grupo.sample_size(10);
    grupo.bench_function("overview de 1.000 configs nos dois lados", |b| {
        b.iter(listar);
    });
    grupo.finish();
}

fn texto_das_configs(c: &mut Criterion) {
    let dir = tempfile::tempdir().unwrap();
    let opcoes = pack_grande::Opcoes {
        mods: 0,
        configs: CONFIGS_COMPARADAS,
        ..pack_grande::Opcoes::default()
    };
    let pack = pack_grande::gerar(&dir.path().join("pack"), &opcoes);
    fs::write(
        pack.raiz.join(".packwizignore"),
        warden_packwiz::hygiene::packwizignore_template(),
    )
    .unwrap();
    let em_lote = || read_texts(&pack.raiz, ConfigOrigin::Pack).len();
    let um_a_um = || {
        let lista = list_files(&pack.raiz, ConfigOrigin::Pack).unwrap();
        let textos = lista.files.iter().filter(|file| !file.binary);
        textos
            .filter_map(|file| {
                read_file(&pack.raiz, ConfigOrigin::Pack, &file.path)
                    .unwrap()
                    .text
            })
            .count()
    };
    assert_eq!(em_lote(), CONFIGS_COMPARADAS);
    assert_eq!(um_a_um(), CONFIGS_COMPARADAS);

    let mut grupo = c.benchmark_group("texto-das-configs");
    grupo.sample_size(10);
    for (medida, operacao) in [
        (
            "texto de 1.000 configs, em lote",
            &em_lote as &dyn Fn() -> usize,
        ),
        ("texto de 1.000 configs, um read_file por arquivo", &um_a_um),
    ] {
        medida::resumir(medida, Duration::from_secs(1), || (), |()| operacao());
        grupo.bench_function(medida, |b| b.iter(operacao));
    }
    grupo.finish();
}

/// O sidecar do packwiz, como os testes da crate o procuram.
fn sidecar() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "packwiz-x86_64-pc-windows-msvc.exe"
    } else {
        "packwiz-x86_64-unknown-linux-gnu"
    };
    let path = std::env::var_os("WARDEN_PACKWIZ_BIN").map_or_else(
        || {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../apps/desktop/src-tauri/binaries")
                .join(name)
        },
        PathBuf::from,
    );
    path.is_file().then_some(path)
}

fn atualizar_indice(c: &mut Criterion) {
    let Some(binary) = sidecar() else {
        eprintln!(
            "A-04 | atualizar índice | pulado: sidecar do packwiz ausente (cargo xtask setup)"
        );
        return;
    };
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let pack = pack_grande::gerar(&dir.path().join("pack"), &pack_grande::Opcoes::default());
    let packwiz = Packwiz::new(
        binary,
        dir.path().join("packwiz-cache"),
        dir.path().join("packwiz-config.toml"),
    );
    let cancel = CancellationToken::new();
    let config = pack.raiz.join(&pack.configs[0]);
    let original = fs::read(&config).unwrap();
    let mut vez = 0u32;
    let mut alterar = || {
        vez += 1;
        let mut bytes = original.clone();
        bytes.extend_from_slice(format!("\n# A-04 {vez}\n").as_bytes());
        fs::write(&config, bytes).unwrap();
    };
    let refresh = || {
        runtime
            .block_on(packwiz.refresh(&pack.raiz, false, RunContext::new(&cancel)))
            .unwrap()
    };
    alterar();
    let relatorio = refresh();
    assert_eq!(
        relatorio.index.files.len(),
        pack_grande::MODS + pack_grande::CONFIGS
    );

    medida::resumir(
        "atualizar índice: packwiz refresh (300 mods + 500 configs)",
        Duration::from_secs(5),
        &mut alterar,
        |()| refresh(),
    );
    let mut grupo = c.benchmark_group("atualizar-indice");
    grupo.sample_size(10);
    grupo.bench_function("packwiz refresh (300 mods + 500 configs)", |b| {
        b.iter_batched(
            &mut alterar,
            |()| refresh(),
            criterion::BatchSize::PerIteration,
        );
    });
    grupo.finish();
}

fn copiar_para_o_link(c: &mut Criterion) {
    let dir = tempfile::tempdir().unwrap();
    let pack = pack_grande::gerar(&dir.path().join("pack"), &pack_grande::Opcoes::default());
    let destino = dir.path().join("copia");
    let cancel = CancellationToken::new();
    // A cópia é apagada no fim de cada medida, como no app.
    let minima = || {
        Staging::for_add(&pack.raiz, &destino, &cancel)
            .unwrap()
            .file_count()
    };
    let inteira = || {
        Staging::copy_from(&pack.raiz, &destino)
            .unwrap()
            .file_count()
    };
    // Os metafiles, o `pack.toml` e o índice.
    assert_eq!(minima(), pack_grande::MODS + 2);
    assert!(inteira() >= pack_grande::MODS + pack_grande::CONFIGS + 2);

    let mut grupo = c.benchmark_group("copia-para-o-link");
    grupo.sample_size(10);
    for (medida, operacao) in [
        (
            "link da CurseForge: cópia só do que o packwiz lê",
            &minima as &dyn Fn() -> usize,
        ),
        ("link da CurseForge: cópia do pack inteiro", &inteira),
    ] {
        medida::resumir(medida, Duration::from_secs(1), || (), |()| operacao());
        grupo.bench_function(medida, |b| b.iter(operacao));
    }
    grupo.finish();
}

/// Um jar mínimo de mod do Fabric, só com o descritor.
fn jar_minimo(n: usize) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    write!(
        zip,
        r#"{{"schemaVersion": 1, "id": "novo{n}", "version": "1.0.{n}"}}"#
    )
    .unwrap();
    zip.finish().unwrap().into_inner()
}

fn arrastar_jars(c: &mut Criterion) {
    let dir = tempfile::tempdir().unwrap();
    let pack = pack_grande::gerar(&dir.path().join("pack"), &pack_grande::Opcoes::default());
    let jars: Vec<(Vec<u8>, FileFacts)> = (0..JARS_ARRASTADOS)
        .map(|n| {
            let bytes = jar_minimo(n);
            let facts = FileFacts::of(&format!("novo-{n}.jar"), &bytes);
            (bytes, facts)
        })
        .collect();
    // Quantos jars tiveram o descritor lido: todos.
    let conferir = || {
        let contents = PackContents::read(&pack.raiz).unwrap();
        jars.iter()
            .filter(|(bytes, facts)| contents.inspect(bytes, facts).mod_info.is_some())
            .count()
    };
    assert_eq!(conferir(), JARS_ARRASTADOS);

    medida::resumir(
        "conferir 100 jars arrastados (300 mods no pack)",
        Duration::from_secs(1),
        || (),
        |()| conferir(),
    );
    let mut grupo = c.benchmark_group("arrastar-jars");
    grupo.sample_size(10);
    grupo.bench_function("conferir 100 jars num pack de 300 mods", |b| {
        b.iter(conferir);
    });
    grupo.finish();
}

criterion_group!(
    benches,
    meus_packs,
    meus_packs_com_commit_por_fora,
    linha_de_pack_nunca_salvo,
    abrir_pack,
    lista_de_configs,
    texto_das_configs,
    atualizar_indice,
    copiar_para_o_link,
    arrastar_jars
);
criterion_main!(benches);
