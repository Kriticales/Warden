//! Os jars de um pack: cache por hash, lista nova, falhas, progresso e cancelamento.

// Auxiliares de teste fora de funções #[test]: falhar com mensagem é o comportamento certo.
#![allow(clippy::expect_used, clippy::panic)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use common::{attention_class, clean_class, jar, mod_jar, stage0_class};
use warden_core::{CancellationToken, DomainError};
use warden_jarmeta::index::{JarIndexCache, PackJar};
use warden_security::cache::SecurityCache;
use warden_security::pack::{Caches, PackOptions, PackScan, scan_pack};
use warden_security::{Error, Origin, ScanLimits, SignatureList};

struct Pack {
    dir: tempfile::TempDir,
    jars: Vec<PackJar>,
    reports: SecurityCache,
    files: JarIndexCache,
}

impl Pack {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("pasta");
        let cache = dir.path().join("cache");
        let mut pack = Self {
            reports: SecurityCache::in_cache_dir(&cache),
            files: JarIndexCache::in_cache_dir(&cache),
            jars: Vec::new(),
            dir,
        };
        pack.add("limpo", &mod_jar(&clean_class()));
        pack.add("atencao", &mod_jar(&attention_class()));
        pack.add("sinal", &mod_jar(&stage0_class("192.0.2.1")));
        pack
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(format!("{name}.jar"))
    }

    fn add(&mut self, name: &str, bytes: &[u8]) {
        std::fs::write(self.path(name), bytes).expect("jar");
        self.jars.push(PackJar::new(
            format!("mods/{name}.pw.toml"),
            self.path(name),
        ));
    }

    fn scan_with(&self, list: &SignatureList) -> PackScan {
        let options = PackOptions {
            caches: Some(Caches {
                reports: &self.reports,
                files: &self.files,
            }),
            limits: ScanLimits::default(),
            cancel: &CancellationToken::new(),
            on_progress: &|_| {},
        };
        scan_pack(&self.jars, list, &options)
    }

    fn scan(&self) -> PackScan {
        self.scan_with(builtin())
    }
}

fn builtin() -> &'static SignatureList {
    SignatureList::builtin().expect("lista")
}

fn read_count(scan: &PackScan) -> usize {
    scan.jars.iter().filter(|jar| jar.read).count()
}

fn findings(scan: &PackScan) -> Vec<usize> {
    let count = |jar: &warden_security::pack::ScannedJar| {
        let report = jar.result.as_ref().expect("lido");
        report.findings_for(Origin::Unofficial).count()
    };
    scan.jars.iter().map(count).collect()
}

#[test]
fn a_segunda_verificacao_nao_le_nenhum_jar() {
    let pack = Pack::new();
    let first = pack.scan();
    assert_eq!(read_count(&first), 3);
    assert_eq!(first.cache_write_failures, 0);
    let items: Vec<_> = first.jars.iter().map(|jar| jar.item.as_str()).collect();
    assert_eq!(
        items,
        [
            "mods/limpo.pw.toml",
            "mods/atencao.pw.toml",
            "mods/sinal.pw.toml"
        ]
    );
    let seen = findings(&first);
    assert_eq!(seen[0], 0);
    assert_eq!(seen[1], 3);
    assert!(seen[2] >= 1);

    let second = pack.scan();
    assert_eq!(read_count(&second), 0);
    assert!(second.jars.iter().all(|jar| jar.from_cache));
    assert_eq!(findings(&second), seen);
}

#[test]
fn com_o_hash_conhecido_o_jar_nem_precisa_existir() {
    let mut pack = Pack::new();
    let first = pack.scan();
    for (jar, scanned) in pack.jars.iter_mut().zip(&first.jars) {
        let report = scanned.result.as_ref().expect("lido");
        jar.sha256 = Some(report.hashes.sha256.to_ascii_uppercase());
        std::fs::remove_file(&jar.path).expect("apagar");
    }
    assert_eq!(findings(&pack.scan()), findings(&first));
}

#[test]
fn jar_trocado_e_lista_nova_fazem_ler_de_novo() {
    let pack = Pack::new();
    pack.scan();
    std::fs::write(pack.path("limpo"), jar(&[("a.txt", b"outro")])).expect("jar");
    assert_eq!(read_count(&pack.scan()), 1);
    assert_eq!(read_count(&pack.scan()), 0);

    let other = SignatureList::parse(
        "formato = 1\ndata = \"2027-01-01\"\n[[regra]]\nid = \"nova\"\nnivel = \"sinal\"\n\
         descricao = \"Nova\"\nfonte = \"https://exemplo.invalid\"\ntextos = [[\"echo warden\"]]\n",
    )
    .expect("lista");
    let again = pack.scan_with(&other);
    assert_eq!(read_count(&again), 3);
    assert_eq!(findings(&again), [0, 1, 0]);
    assert_eq!(read_count(&pack.scan_with(&other)), 0);
}

#[test]
fn cache_estragado_e_ignorado() {
    let pack = Pack::new();
    pack.scan();
    for entry in std::fs::read_dir(pack.dir.path().join("cache/security")).expect("cache") {
        std::fs::write(entry.expect("arquivo").path(), "{\"listVersion\":").expect("estragar");
    }
    assert_eq!(read_count(&pack.scan()), 3);
    assert_eq!(read_count(&pack.scan()), 0);
    // Um texto que não é hash nunca vira caminho.
    assert_eq!(pack.reports.path_for("../../fora"), None);
    assert_eq!(pack.reports.path_for(&"A".repeat(64)), None);
}

#[test]
fn um_jar_ruim_nao_atrapalha_os_outros() {
    let mut pack = Pack::new();
    pack.add("ruim", b"nada");
    pack.jars
        .push(PackJar::new("mods/falta.jar", "nao/existe.jar"));
    let scan = pack.scan();
    assert_eq!(scan.jars.len(), 5);
    assert!(scan.jars[..3].iter().all(|jar| jar.result.is_ok()));
    let error = |index: usize| scan.jars[index].result.as_ref().expect_err("falha");
    assert!(matches!(error(3), Error::InvalidArchive { .. }));
    assert!(matches!(error(4), Error::Read { .. }));
    assert!(error(4).retryable());
}

#[test]
fn sem_cache_e_com_limite_de_tamanho() {
    let pack = Pack::new();
    let options = PackOptions {
        caches: None,
        limits: ScanLimits {
            max_file_bytes: 10,
            ..ScanLimits::default()
        },
        cancel: &CancellationToken::new(),
        on_progress: &|_| {},
    };
    let scan = scan_pack(&pack.jars, builtin(), &options);
    for jar in &scan.jars {
        assert!(matches!(
            jar.result,
            Err(Error::FileTooLarge { limit: 10, .. })
        ));
    }
    assert!(!pack.dir.path().join("cache").exists());
    assert!(scan_pack(&[], builtin(), &options).jars.is_empty());
}

#[test]
fn falha_ao_gravar_o_cache_nao_perde_o_resultado() {
    let mut pack = Pack::new();
    let blocked = pack.dir.path().join("arquivo");
    std::fs::write(&blocked, "não é pasta").expect("arquivo");
    pack.reports = SecurityCache::new(Path::new(&blocked).to_owned());
    let scan = pack.scan();
    assert_eq!(scan.cache_write_failures, 3);
    assert_eq!(findings(&scan)[1], 3);
}

#[test]
fn progresso_e_cancelamento() {
    let mut pack = Pack::new();
    for index in 0..40 {
        let class = clean_class();
        pack.add(&format!("m{index}"), &mod_jar(&class));
    }
    let cancel = CancellationToken::new();
    let seen = Mutex::new(Vec::new());
    let on_progress = |done: usize| {
        seen.lock().expect("trava").push(done);
        if done == 5 {
            cancel.cancel();
        }
    };
    let options = PackOptions {
        caches: None,
        limits: ScanLimits::default(),
        cancel: &cancel,
        on_progress: &on_progress,
    };
    let scan = scan_pack(&pack.jars, builtin(), &options);
    assert!(scan.cancelled);
    assert!(scan.jars.len() >= 5 && scan.jars.len() < 43);
    assert!(scan.jars.iter().all(|jar| jar.result.is_ok()));
    let mut seen = seen.into_inner().expect("trava");
    seen.sort_unstable();
    assert_eq!(seen, (1..=scan.jars.len()).collect::<Vec<_>>());
}
