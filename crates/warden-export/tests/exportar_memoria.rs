//! Quanto da memória a prévia e a exportação usam num pack com muitos bytes próprios (mundos
//! dentro de `config/`, jars locais). Um alocador que conta os bytes vivos guarda o pico de cada
//! medida.
//!
//! Este arquivo é um binário de teste à parte: o alocador vale só aqui, e os testes medem um de
//! cada vez.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stderr,
    unsafe_code
)]
#![allow(linker_messages)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use warden_core::CancellationToken;
use warden_export::{ExportFormat, ExportPreview, ExportSource, export, preview};
use warden_packwiz::PackManifest;
use warden_packwiz_cli::{Packwiz, RunContext};
use warden_versioning::{Identity, InitialPoint, Moment, PackRepo, SaveVersion};

/// O alocador do sistema, contando os bytes vivos e o pico deles.
struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn grew(bytes: usize) {
    let live = LIVE.fetch_add(bytes, Ordering::Relaxed) + bytes;
    PEAK.fetch_max(live, Ordering::Relaxed);
}

// SAFETY: repassa cada chamada ao alocador do sistema sem mudar o `Layout` nem o ponteiro; só
// soma e subtrai o tamanho em contadores atômicos.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: o mesmo contrato de `GlobalAlloc::alloc`, repassado.
        let pointer = unsafe { System.alloc(layout) };
        if !pointer.is_null() {
            grew(layout.size());
        }
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: o ponteiro veio de `alloc`/`realloc` deste alocador com este `Layout`.
        unsafe { System.dealloc(pointer, layout) };
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: o mesmo contrato de `GlobalAlloc::realloc`, repassado.
        let moved = unsafe { System.realloc(pointer, layout, new_size) };
        if !moved.is_null() {
            LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
            grew(new_size);
        }
        moved
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner)
}

/// O resultado de `work` e quantos bytes ele chegou a ter vivos ao mesmo tempo.
fn peak_of<T>(work: impl FnOnce() -> T) -> (T, usize) {
    let before = LIVE.load(Ordering::Relaxed);
    PEAK.store(before, Ordering::Relaxed);
    let result = work();
    let peak = PEAK.load(Ordering::Relaxed).saturating_sub(before);
    (result, peak)
}

const FILES: usize = 32;
const FILE_BYTES: usize = 1024 * 1024;
const CONTENT: usize = FILES * FILE_BYTES;

/// Pack com 32 MiB em `config/`, em arquivos de 1 MiB.
fn big_pack(root: &Path) {
    fs::create_dir_all(root.join("config")).unwrap();
    let mut index = "hash-format = \"sha256\"\n".to_owned();
    for n in 0..FILES {
        let bytes = vec![u8::try_from(n).unwrap(); FILE_BYTES];
        fs::write(root.join(format!("config/{n:02}.mca")), bytes).unwrap();
        write!(
            &mut index,
            "\n[[files]]\nfile = \"config/{n:02}.mca\"\nhash = \"\"\n"
        )
        .unwrap();
    }
    fs::write(root.join("index.toml"), index).unwrap();
    fs::write(
        root.join("pack.toml"),
        PackManifest::new("Teste", "1.21.1").to_toml_string(),
    )
    .unwrap();
}

/// A prévia só precisa dos tamanhos: não carrega o conteúdo do pack, da pasta nem da versão.
#[test]
fn previa_nao_carrega_o_conteudo_do_pack() {
    let _alone = alone();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    big_pack(root);
    let identity = Identity::for_pack("Autor", None);
    let when = Moment::now_utc();
    let repo = PackRepo::init(root, InitialPoint::Created, &identity, when).unwrap();
    // Sem nada mudado desde o começo do histórico não há versão a salvar.
    fs::write(root.join("fora-do-indice.txt"), b"nota").unwrap();
    repo.save_version(&SaveVersion {
        version: "1.0.0",
        tag_message: "1.0.0",
        identity: &identity,
        when,
        mark_final: false,
    })
    .unwrap();
    let configs = |preview: &ExportPreview| {
        preview
            .files
            .iter()
            .filter(|file| file.config)
            .map(|file| file.bytes)
            .collect::<Vec<_>>()
    };
    let saved = ExportSource::Saved {
        version: "1.0.0".into(),
    };
    for source in [ExportSource::Current, saved] {
        let (result, peak) = peak_of(|| preview(root, &source));
        eprintln!("prévia de {CONTENT} bytes ({source:?}): pico de {peak} bytes");
        assert_eq!(
            configs(&result.unwrap()),
            [u64::try_from(FILE_BYTES).unwrap(); FILES],
            "{source:?}"
        );
        assert!(
            peak < CONTENT / 4,
            "{source:?}: pico de {peak} bytes para {CONTENT} bytes de conteúdo"
        );
    }
}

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
    if path.is_file() {
        return Some(path);
    }
    assert_ne!(
        std::env::var("WARDEN_REQUIRE_EXTERNALS").ok().as_deref(),
        Some("1"),
        "WARDEN_REQUIRE_EXTERNALS=1, mas o packwiz não está em {}",
        path.display()
    );
    None
}

/// A conferência do refresh não segura uma segunda cópia do conteúdo do pack.
#[test]
fn exportar_nao_guarda_o_conteudo_do_pack_duas_vezes() {
    let _alone = alone();
    let Some(binary) = sidecar() else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let pack = temp.path().join("pack");
    big_pack(&pack);
    let cli = Packwiz::new(
        binary,
        temp.path().join("cache"),
        temp.path().join("packwiz.toml"),
    );
    let cancel = CancellationToken::new();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime
        .block_on(cli.refresh(&pack, false, RunContext::new(&cancel)))
        .unwrap();
    let (result, peak) = peak_of(|| {
        runtime.block_on(export(
            &pack,
            &ExportSource::Current,
            ExportFormat::Folder,
            &temp.path().join("saida"),
            &temp.path().join("staging"),
            &cli,
            &cancel,
        ))
    });
    assert_eq!(result.unwrap().files.len(), FILES + 2);
    eprintln!("exportar {CONTENT} bytes: pico de {peak} bytes");
    assert!(
        peak < CONTENT / 2 * 3,
        "pico de {peak} bytes para {CONTENT} bytes de conteúdo"
    );
}
