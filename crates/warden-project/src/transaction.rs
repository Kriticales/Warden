//! Escrita atômica e reversível na pasta de um pack.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use warden_core::{
    CancellationToken, TEMP_SUFFIX, atomic_write, error_chain, fault, remove_file_with_retry,
    rename_with_retry, resolve_inside,
};
use warden_packwiz::hash::hash_bytes;
use warden_packwiz::hygiene::ensure_required_block;
use warden_packwiz::{HashFormat, PACKWIZIGNORE_FILE, PackIndex, PackManifest, ignore_text};
use warden_packwiz_cli::{Packwiz, RunContext};

use crate::{Error, ProjectErrorCode as Code, Result};

enum Change {
    Write(Vec<u8>),
    Delete,
}

/// Acima deste tamanho, um arquivo a apagar não vai para a memória: a transação o renomeia para
/// um vizinho temporário e só o apaga no fim.
const LARGE_FILE_BYTES: u64 = 1024 * 1024;

/// Numera os vizinhos temporários dos arquivos grandes apagados neste processo.
static ASIDE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Como o arquivo estava quando a mudança foi planejada. Sem `Clone`: o conteúdo passa para
/// [`Before`] sem uma segunda cópia na memória.
#[derive(PartialEq, Eq)]
enum Planned {
    Missing,
    Bytes(Vec<u8>),
    /// Arquivo grande a apagar, reconhecido pelo tamanho e pela data.
    Large {
        len: u64,
        modified: SystemTime,
    },
}

/// Como devolver um arquivo ao estado anterior.
enum Before {
    Missing,
    Bytes(Vec<u8>),
    /// O arquivo original, renomeado para este caminho.
    SetAside(PathBuf),
}

impl Before {
    fn read(path: &Path) -> Result<Self> {
        Ok(read_optional(path)?.map_or(Self::Missing, Self::Bytes))
    }
}

/// Plano de mutação. O chamador mantém a trava de escrita do pack até `commit` terminar.
pub struct PackTransaction {
    root: PathBuf,
    changes: BTreeMap<PathBuf, Change>,
    expected: BTreeMap<PathBuf, Planned>,
    #[cfg(test)]
    fail_after: Option<usize>,
}

impl PackTransaction {
    /// Inicia a transação sobre uma pasta já existente.
    #[must_use]
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            changes: BTreeMap::new(),
            expected: BTreeMap::new(),
            #[cfg(test)]
            fail_after: None,
        }
    }

    /// Planeja escrever bytes em um caminho relativo seguro.
    pub fn write(&mut self, relative: &str, bytes: Vec<u8>) -> Result<()> {
        let path = self.path(relative)?;
        self.remember(&path, Planned::read)?;
        self.changes.insert(path, Change::Write(bytes));
        Ok(())
    }

    /// Planeja apagar um arquivo relativo seguro.
    pub fn delete(&mut self, relative: &str) -> Result<()> {
        let path = self.path(relative)?;
        self.remember(&path, |path| {
            Planned::large(path).map_or_else(|| Planned::read(path), Ok)
        })?;
        self.changes.insert(path, Change::Delete);
        Ok(())
    }

    fn path(&self, relative: &str) -> Result<PathBuf> {
        if relative.is_empty() || relative == "." {
            return Err(Error::new(Code::InvalidInput, "caminho vazio"));
        }
        resolve_inside(&self.root, relative)
            .map_err(|e| Error::new(Code::InvalidInput, e.to_string()))
    }

    fn remember(
        &mut self,
        path: &Path,
        current: impl FnOnce(&Path) -> Result<Planned>,
    ) -> Result<()> {
        if !self.expected.contains_key(path) {
            self.expected.insert(path.to_path_buf(), current(path)?);
        }
        Ok(())
    }

    fn required_block(&mut self) -> Result<()> {
        let path = self.root.join(PACKWIZIGNORE_FILE);
        let original = match self.changes.get(&path) {
            Some(Change::Write(bytes)) => Some(bytes.clone()),
            _ => read_optional(&path)?,
        };
        let text = original
            .as_deref()
            .map(|bytes| ignore_text(PACKWIZIGNORE_FILE, bytes))
            .transpose()
            .map_err(|e| Error::new(Code::InvalidPack, e.to_string()))?;
        let fixed = ensure_required_block(text.as_deref());
        if !fixed.added.is_empty() {
            // Só o bloco é novo: os bytes de quem escreveu o arquivo não mudam.
            let mut bytes = original.unwrap_or_default();
            bytes.extend_from_slice(fixed.appended.as_bytes());
            self.write(PACKWIZIGNORE_FILE, bytes)?;
        }
        Ok(())
    }

    /// Quantos bytes do conteúdo anterior o plano mantém na memória.
    #[cfg(test)]
    fn retained_bytes(&self) -> usize {
        self.expected
            .values()
            .map(|planned| match planned {
                Planned::Bytes(bytes) => bytes.len(),
                Planned::Missing | Planned::Large { .. } => 0,
            })
            .sum()
    }

    /// Confere o estado planejado, grava cada arquivo, atualiza o índice e reverte em falha.
    pub async fn commit(
        self,
        packwiz: &Packwiz,
        cancel: &CancellationToken,
    ) -> Result<Vec<String>> {
        self.commit_inner(Some((packwiz, cancel))).await
    }

    /// Grava arquivos de controle de uma importação sem alterar o índice existente.
    pub async fn commit_without_refresh(self) -> Result<Vec<String>> {
        self.commit_inner(None).await
    }

    async fn commit_inner(
        mut self,
        refresh: Option<(&Packwiz, &CancellationToken)>,
    ) -> Result<Vec<String>> {
        self.required_block()?;
        for (path, expected) in &self.expected {
            if !expected.still_matches(path)? {
                return Err(Error::new(
                    Code::PackChangedExternally,
                    path.display().to_string(),
                ));
            }
        }
        let mut previous = BTreeMap::new();
        let mut touched = Vec::new();
        let mut created_dirs = Vec::new();
        let manifest_path = self.root.join("pack.toml");
        let index_path = fs::read_to_string(&manifest_path)
            .ok()
            .and_then(|text| warden_packwiz::PackManifest::parse(&text).ok())
            .and_then(|pack| resolve_inside(&self.root, &pack.value.index.file).ok())
            .unwrap_or_else(|| self.root.join("index.toml"));
        let refresh_files = [manifest_path.clone(), index_path.clone()];
        for path in &refresh_files {
            previous.insert(path.clone(), Before::read(path)?);
        }
        for (step, (path, change)) in self.changes.iter().enumerate() {
            if let Some(parent) = path.parent() {
                let mut cursor = parent;
                while cursor.starts_with(&self.root) && cursor != self.root && !cursor.exists() {
                    created_dirs.push(cursor.to_path_buf());
                    cursor = cursor.parent().unwrap_or(&self.root);
                }
            }
            let before = match self.expected.remove(path) {
                Some(Planned::Bytes(bytes)) => Ok(Before::Bytes(bytes)),
                Some(Planned::Large { .. }) => match previous.remove(path) {
                    // O manifesto e o índice já estão na memória, e o `refresh` pode recriá-los.
                    Some(read) => Ok(read),
                    None => set_aside(path).map(Before::SetAside),
                },
                Some(Planned::Missing) | None => Ok(Before::Missing),
            };
            let result = before.and_then(|before| {
                previous.insert(path.clone(), before);
                touched.push(path.clone());
                apply(path, change)
            });
            #[cfg(test)]
            let result = result.and_then(|()| {
                if self.fail_after == Some(step) {
                    Err(Error::new(Code::Internal, "falha injetada"))
                } else {
                    Ok(())
                }
            });
            #[cfg(not(test))]
            let _ = step;
            if let Err(error) = result {
                let not_undone = restore(&self.root, &mut previous, &touched);
                remove_created_dirs(&created_dirs);
                return Err(error.not_undone(&not_undone));
            }
        }
        if let Some((packwiz, cancel)) = refresh
            && let Err(error) =
                refresh_index(&self.root, &manifest_path, &index_path, packwiz, cancel).await
        {
            let mut rollback = touched.clone();
            rollback.extend(refresh_files);
            // O que faltar aqui ainda tem a segunda restauração, a que vale para o erro.
            restore(&self.root, &mut previous, &rollback);
            // O erro que interessa é o do primeiro `refresh`; o resultado deste não muda nada,
            // porque a restauração seguinte devolve o índice e o manifesto anteriores.
            let _ = packwiz
                .refresh(&self.root, false, RunContext::new(cancel))
                .await;
            let not_undone = restore(&self.root, &mut previous, &rollback);
            remove_created_dirs(&created_dirs);
            return Err(error.not_undone(&not_undone));
        }
        discard_set_aside(&self.root, &previous);
        Ok(touched
            .iter()
            .map(|path| relative_to(&self.root, path))
            .collect())
    }
}

/// Roda o `refresh` e tira do índice os arquivos novos das pastas de dados do jogo que o pack não
/// distribui (ADR-0335): o que é distribuído é o que o índice lista antes dele.
async fn refresh_index(
    root: &Path,
    manifest_path: &Path,
    index_path: &Path,
    packwiz: &Packwiz,
    cancel: &CancellationToken,
) -> Result<()> {
    // Um índice que não existe ou não se lê não distribui nada; o `refresh` cuida do erro.
    let before = read_optional(index_path)?
        .and_then(|bytes| parse_index(&bytes).ok())
        .map(|index| listed(&index))
        .unwrap_or_default();
    packwiz
        .refresh(root, false, RunContext::new(cancel))
        .await?;
    let Some(bytes) = read_optional(index_path)? else {
        return Ok(());
    };
    let mut index = parse_index(&bytes)?;
    let out = warden_versioning::unlisted_game_data(root, &before, &listed(&index))
        .map_err(|e| Error::new(Code::Internal, e.to_string()))?;
    if out.is_empty() {
        return Ok(());
    }
    index.files.retain(|entry| !out.contains(&entry.file));
    let text = index.to_toml_string();
    let manifest = read_optional(manifest_path)?
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .ok_or_else(|| Error::new(Code::InvalidPack, "pack.toml ilegível"))?;
    let old_hash = PackManifest::parse(&manifest)
        .map_err(|e| Error::new(Code::InvalidPack, e.to_string()))?
        .value
        .index
        .hash;
    let hash = hash_bytes(HashFormat::Sha256, text.as_bytes());
    apply(index_path, &Change::Write(text.into_bytes()))?;
    // Só o hash muda no `pack.toml`; com `no-internal-hashes` ele não existe.
    if !old_hash.is_empty() {
        apply(
            manifest_path,
            &Change::Write(manifest.replacen(&old_hash, &hash, 1).into_bytes()),
        )?;
    }
    Ok(())
}

fn parse_index(bytes: &[u8]) -> Result<PackIndex> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| Error::new(Code::InvalidPack, "o índice não está em UTF-8"))?;
    PackIndex::parse(text)
        .map(|parsed| parsed.value)
        .map_err(|e| Error::new(Code::InvalidPack, e.to_string()))
}

fn listed(index: &PackIndex) -> Vec<String> {
    index.files.iter().map(|entry| entry.file.clone()).collect()
}

impl Planned {
    fn read(path: &Path) -> Result<Self> {
        Ok(read_optional(path)?.map_or(Self::Missing, Self::Bytes))
    }

    /// O arquivo pelo tamanho e pela data, se for grande. `None` também quando o disco não
    /// responde: quem chama cai na leitura, que devolve o erro.
    fn large(path: &Path) -> Option<Self> {
        let meta = fs::metadata(path).ok()?;
        if !meta.is_file() || meta.len() <= LARGE_FILE_BYTES {
            return None;
        }
        Some(Self::Large {
            len: meta.len(),
            modified: meta.modified().ok()?,
        })
    }

    /// Se o arquivo no disco continua como estava no plano.
    fn still_matches(&self, path: &Path) -> Result<bool> {
        if matches!(self, Self::Large { .. })
            && let Some(current) = Self::large(path)
        {
            return Ok(&current == self);
        }
        Ok(&Self::read(path)? == self)
    }
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::new(
            Code::Internal,
            format!("{}: {e}", path.display()),
        )),
    }
}

fn apply(path: &Path, change: &Change) -> Result<()> {
    match change {
        Change::Write(bytes) => {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| Error::new(Code::Internal, e.to_string()))?;
            }
            atomic_write(path, bytes).map_err(|e| Error::new(Code::Internal, e.to_string()))
        }
        Change::Delete => {
            remove_if_present(path).map_err(|e| Error::new(Code::Internal, e.to_string()))
        }
    }
}

/// Tira do lugar um arquivo grande a apagar, sem copiar o conteúdo, e devolve o vizinho
/// temporário. O nome é curto (o original pode já estar no limite do sistema) e nunca o de um
/// arquivo que existe: a sobra de uma queda pode ser a única cópia do que havia ali. O
/// `.packwizignore` do pack deixa `*.warden-tmp` fora do índice.
fn set_aside(path: &Path) -> Result<PathBuf> {
    let aside = loop {
        let counter = ASIDE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let name = format!(
            ".warden-delete-{}-{counter}{TEMP_SUFFIX}",
            std::process::id()
        );
        let candidate = path.with_file_name(name);
        if fs::symlink_metadata(&candidate).is_err() {
            break candidate;
        }
    };
    rename_with_retry(path, &aside).map_err(|e| {
        Error::new(
            Code::Internal,
            format!("não foi possível apagar {}: {e}", path.display()),
        )
    })?;
    Ok(aside)
}

/// Devolve ao lugar um arquivo que [`set_aside`] tirou.
fn return_large(aside: &Path, path: &Path) -> std::io::Result<()> {
    fault::check("pack_transaction.return_large")?;
    rename_with_retry(aside, path)
}

/// Apaga de vez os arquivos grandes, com a mudança já concluída. Falhar aqui não desfaz nada: a
/// sobra é um `*.warden-tmp`, que não entra no índice.
fn discard_set_aside(root: &Path, previous: &BTreeMap<PathBuf, Before>) {
    for before in previous.values() {
        if let Before::SetAside(aside) = before
            && let Err(error) = remove_if_present(aside)
        {
            tracing::warn!(
                arquivo = %relative_to(root, aside),
                erro = %error,
                "temporário de arquivo grande não apagado"
            );
        }
    }
}

/// Caminho relativo à pasta do pack, com `/`: o que pode aparecer num erro sem expor a pasta
/// pessoal.
fn relative_to(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Devolve os arquivos tocados ao estado anterior, sem parar no primeiro que falhar. Devolve os
/// caminhos relativos dos que não voltaram, com o motivo no registro do app.
fn restore(
    root: &Path,
    previous: &mut BTreeMap<PathBuf, Before>,
    touched: &[PathBuf],
) -> Vec<String> {
    let mut not_undone = Vec::new();
    for path in touched.iter().rev() {
        let mut relative = relative_to(root, path);
        let restored = match previous.get(path) {
            Some(Before::Bytes(bytes)) => atomic_write(path, bytes).map_err(|e| error_chain(&e)),
            Some(Before::Missing) => remove_if_present(path).map_err(|e| e.to_string()),
            Some(Before::SetAside(aside)) => match return_large(aside, path) {
                Ok(()) => {
                    // Já está no lugar: a segunda restauração não tem mais o que devolver.
                    previous.remove(path);
                    Ok(())
                }
                Err(e) => {
                    let aside = relative_to(root, aside);
                    relative = format!("{relative} (o conteúdo ficou em {aside})");
                    Err(e.to_string())
                }
            },
            None => Ok(()),
        };
        if let Err(reason) = restored {
            tracing::error!(arquivo = %relative, erro = %reason, "arquivo do pack não restaurado");
            not_undone.push(relative);
        }
    }
    not_undone
}

/// Apaga um arquivo; já não existir conta como apagado. No Windows, um leitor que ainda segura o
/// arquivo (antivírus) solta em instantes; a remoção espera só esse erro (ARCHITECTURE §15).
fn remove_if_present(path: &Path) -> std::io::Result<()> {
    match remove_file_with_retry(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn remove_created_dirs(paths: &[PathBuf]) {
    let mut sorted = paths.to_vec();
    sorted.sort_by_key(|path| std::cmp::Reverse(path.components().count()));
    sorted.dedup();
    for path in sorted {
        // Melhor esforço: `remove_dir` recusa a pasta que ganhou conteúdo de outro programa, e
        // uma pasta vazia a mais não muda o pack.
        let _ = fs::remove_dir(path);
    }
}

#[cfg(test)]
mod tests {
    use warden_core::{CoreErrorCode, DomainCode, DomainError as _};

    use super::*;

    /// Um pack mínimo com `a.txt` e uma transação que o troca de `antes` para `depois`.
    fn change_a_txt(root: &Path) -> PackTransaction {
        let manifest = warden_packwiz::PackManifest::new("Teste", "1.20.1").to_toml_string();
        let index = warden_packwiz::PackIndex::default().to_toml_string();
        fs::write(root.join("pack.toml"), manifest).unwrap();
        fs::write(root.join("index.toml"), index).unwrap();
        fs::write(root.join("a.txt"), b"antes").unwrap();
        let mut tx = PackTransaction::new(root.to_path_buf());
        tx.write("a.txt", b"depois".to_vec()).unwrap();
        tx
    }

    fn packwiz_at(binary: PathBuf, root: &Path) -> Packwiz {
        Packwiz::new(binary, root.join("cache"), root.join("config.toml"))
    }

    #[tokio::test]
    async fn erro_do_packwiz_guarda_a_causa_e_os_parametros() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let binary = root.join("inexistente.exe");
        let error = change_a_txt(root)
            .commit(&packwiz_at(binary.clone(), root), &CancellationToken::new())
            .await
            .unwrap_err();
        assert_eq!(error.code, Code::Internal);
        assert_eq!(
            error.params().get("path"),
            Some(&binary.display().to_string())
        );
        assert!(!error.retryable());
    }

    #[tokio::test]
    async fn erro_do_packwiz_traz_as_ultimas_linhas_da_saida() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        // O próprio executável de teste faz o papel de um packwiz que recusa o comando: ele não
        // conhece `--config`, explica isso na saída e termina com erro.
        let cli = packwiz_at(std::env::current_exe().unwrap(), root);
        let error = change_a_txt(root)
            .commit(&cli, &CancellationToken::new())
            .await
            .unwrap_err();
        let detail = error.detail().unwrap();
        assert!(
            detail.starts_with("packwiz refresh terminou com o código"),
            "{detail}"
        );
        assert!(detail.contains("Saída do packwiz"), "{detail}");
        assert!(detail.contains("Unrecognized option"), "{detail}");
        assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"antes");
    }

    #[tokio::test]
    async fn cancelar_durante_o_packwiz_sai_como_cancelamento() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let cli = packwiz_at(std::env::current_exe().unwrap(), root);
        let cancel = CancellationToken::new();
        cancel.cancel();
        let error = change_a_txt(root).commit(&cli, &cancel).await.unwrap_err();
        assert_eq!(error.code(), DomainCode::Core(CoreErrorCode::Cancelled));
        assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"antes");
    }

    #[tokio::test]
    async fn falha_ao_desfazer_a_escrita_diz_o_arquivo() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut tx = change_a_txt(root);
        tx.fail_after = Some(1);
        // `.packwizignore` e `a.txt` são gravados; a volta do `a.txt` falha.
        let _armed = fault::arm_after("atomic_write.before_write", 2);
        let error = tx.commit_without_refresh().await.unwrap_err();
        assert_eq!(error.code, Code::Internal);
        assert!(error.detail.contains("falha injetada"), "{}", error.detail);
        assert!(
            error.detail.contains("não foi possível desfazer: a.txt"),
            "{}",
            error.detail
        );
        assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"depois");
        // O resto volta mesmo assim.
        assert!(!root.join(".packwizignore").exists());
    }

    #[tokio::test]
    async fn depois_do_refresh_so_conta_o_que_a_ultima_restauracao_nao_desfez() {
        // Gravações: `.packwizignore` e `a.txt`; cada restauração regrava `index.toml`,
        // `pack.toml` e `a.txt`, nesta ordem.
        for (successes, not_undone) in [(2, None), (5, Some("index.toml")), (7, Some("a.txt"))] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let tx = change_a_txt(root);
            let cli = packwiz_at(root.join("inexistente.exe"), root);
            let _armed = fault::arm_after("atomic_write.before_write", successes);
            let error = tx
                .commit(&cli, &CancellationToken::new())
                .await
                .unwrap_err();
            assert_eq!(fault::hits("atomic_write.before_write"), 8);
            assert!(
                error.detail.contains("packwiz não encontrado"),
                "{}",
                error.detail
            );
            match not_undone {
                Some(path) => assert!(
                    error
                        .detail
                        .contains(&format!("não foi possível desfazer: {path}\n")),
                    "{}",
                    error.detail
                ),
                None => assert!(!error.detail.contains("desfazer"), "{}", error.detail),
            }
        }
    }

    #[tokio::test]
    async fn reverte_falha_injetada_em_cada_escrita() {
        for failed_step in 0..=3 {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            fs::write(root.join("a.txt"), b"antes").unwrap();
            let mut tx = PackTransaction::new(root.to_path_buf());
            tx.write("a.txt", b"depois".to_vec()).unwrap();
            tx.write("b.txt", b"novo".to_vec()).unwrap();
            tx.write(".warden/project.toml", b"id = 'x'".to_vec())
                .unwrap();
            tx.fail_after = Some(failed_step);
            let error = tx.commit_without_refresh().await.unwrap_err();
            assert_eq!(error.code, Code::Internal);
            assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"antes");
            assert!(!root.join("b.txt").exists());
            assert!(!root.join(".packwizignore").exists());
            assert!(!root.join(".warden").exists());
        }
    }

    /// Grava um arquivo acima de [`LARGE_FILE_BYTES`] e devolve o conteúdo dele.
    fn write_large(path: &Path) -> Vec<u8> {
        let bytes: Vec<u8> = (0..=u8::MAX).cycle().take(3 * 1024 * 1024).collect();
        fs::write(path, &bytes).unwrap();
        bytes
    }

    /// Compara sem `assert_eq!`, que imprimiria megabytes numa falha.
    fn has_bytes(path: &Path, expected: &[u8]) -> bool {
        fs::read(path).unwrap() == expected
    }

    fn temporaries(root: &Path) -> Vec<String> {
        fs::read_dir(root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".warden-tmp"))
            .collect()
    }

    #[tokio::test]
    async fn exclusao_de_arquivo_grande_nao_guarda_o_conteudo_na_memoria() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_large(&root.join("grande.dat"));
        fs::write(root.join("pequeno.txt"), b"12345").unwrap();
        let mut tx = PackTransaction::new(root.to_path_buf());
        tx.delete("grande.dat").unwrap();
        tx.delete("pequeno.txt").unwrap();
        assert_eq!(tx.retained_bytes(), 5);
        let changed = tx.commit_without_refresh().await.unwrap();
        assert_eq!(changed, [".packwizignore", "grande.dat", "pequeno.txt"]);
        assert!(!root.join("grande.dat").exists());
        assert!(!root.join("pequeno.txt").exists());
        assert_eq!(temporaries(root), Vec::<String>::new());
    }

    #[tokio::test]
    async fn falha_depois_de_apagar_arquivo_grande_devolve_os_mesmos_bytes() {
        // A falha logo depois da exclusão e a do `refresh`, que restaura duas vezes.
        for with_refresh in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let mut tx = change_a_txt(root);
            let bytes = write_large(&root.join("grande.dat"));
            tx.delete("grande.dat").unwrap();
            let error = if with_refresh {
                let cli = packwiz_at(root.join("inexistente.exe"), root);
                tx.commit(&cli, &CancellationToken::new()).await
            } else {
                tx.fail_after = Some(2);
                tx.commit_without_refresh().await
            }
            .unwrap_err();
            assert!(!error.detail.contains("desfazer"), "{}", error.detail);
            assert!(has_bytes(&root.join("grande.dat"), &bytes));
            assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"antes");
            assert_eq!(temporaries(root), Vec::<String>::new());
        }
    }

    #[tokio::test]
    async fn arquivo_grande_que_nao_volta_diz_onde_o_conteudo_ficou() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let bytes = write_large(&root.join("grande.dat"));
        let mut tx = PackTransaction::new(root.to_path_buf());
        tx.delete("grande.dat").unwrap();
        tx.fail_after = Some(1);
        let _armed = fault::arm("pack_transaction.return_large");
        let error = tx.commit_without_refresh().await.unwrap_err();
        let kept = temporaries(root);
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert!(
            error.detail.contains(&format!(
                "não foi possível desfazer: grande.dat (o conteúdo ficou em {})",
                kept[0]
            )),
            "{}",
            error.detail
        );
        assert!(has_bytes(&root.join(&kept[0]), &bytes));
    }

    #[tokio::test]
    async fn arquivo_grande_mudado_por_fora_nao_e_apagado() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut bytes = write_large(&root.join("grande.dat"));
        let mut tx = PackTransaction::new(root.to_path_buf());
        tx.delete("grande.dat").unwrap();
        bytes.push(0);
        fs::write(root.join("grande.dat"), &bytes).unwrap();
        let error = tx.commit_without_refresh().await.unwrap_err();
        assert_eq!(error.code, Code::PackChangedExternally);
        assert!(has_bytes(&root.join("grande.dat"), &bytes));
    }

    #[tokio::test]
    async fn escrever_depois_de_apagar_arquivo_grande_vale_a_escrita() {
        for fails in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let bytes = write_large(&root.join("grande.dat"));
            let mut tx = PackTransaction::new(root.to_path_buf());
            tx.delete("grande.dat").unwrap();
            tx.write("grande.dat", b"novo".to_vec()).unwrap();
            tx.fail_after = fails.then_some(1);
            assert_eq!(tx.commit_without_refresh().await.is_err(), fails);
            let expected = if fails { bytes } else { b"novo".to_vec() };
            assert!(has_bytes(&root.join("grande.dat"), &expected));
            assert_eq!(temporaries(root), Vec::<String>::new());
        }
    }

    #[tokio::test]
    async fn detecta_alteracao_externa_antes_de_escrever() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("a.txt"), b"antes").unwrap();
        let mut tx = PackTransaction::new(root.to_path_buf());
        tx.write("a.txt", b"depois".to_vec()).unwrap();
        fs::write(root.join("a.txt"), b"externo").unwrap();
        let error = tx.commit_without_refresh().await.unwrap_err();
        assert_eq!(error.code, Code::PackChangedExternally);
        assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"externo");
    }

    #[tokio::test]
    async fn falha_do_refresh_restaura_manifesto_indice_e_arquivos() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let manifest = warden_packwiz::PackManifest::new("Teste", "1.20.1").to_toml_string();
        let index = warden_packwiz::PackIndex::default().to_toml_string();
        fs::write(root.join("pack.toml"), &manifest).unwrap();
        fs::write(root.join("index.toml"), &index).unwrap();
        let mut tx = PackTransaction::new(root.to_path_buf());
        tx.write("config/teste.txt", b"novo".to_vec()).unwrap();
        let cli = Packwiz::new(
            root.join("inexistente.exe"),
            root.join("cache"),
            root.join("config.toml"),
        );
        assert!(tx.commit(&cli, &CancellationToken::new()).await.is_err());
        assert_eq!(
            fs::read_to_string(root.join("pack.toml")).unwrap(),
            manifest
        );
        assert_eq!(fs::read_to_string(root.join("index.toml")).unwrap(), index);
        assert!(!root.join("config").exists());
        assert!(!root.join(".packwizignore").exists());
    }

    #[tokio::test]
    async fn packwizignore_fora_de_utf8_so_ganha_o_bloco_no_fim() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let original = b"# configura\xe7\xf5es\r\n/logs/";
        fs::write(root.join(".packwizignore"), original).unwrap();
        let mut tx = PackTransaction::new(root.to_path_buf());
        tx.write("a.txt", b"novo".to_vec()).unwrap();
        tx.commit_without_refresh().await.unwrap();
        let mut expected = original.to_vec();
        expected.extend_from_slice(
            "\r\n# Bloco obrigatório do Warden:\r\n/.warden/\r\n/CHANGELOG.md\r\n/README.md\r\n*.warden-tmp\r\n"
                .as_bytes(),
        );
        assert_eq!(fs::read(root.join(".packwizignore")).unwrap(), expected);
        assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"novo");
    }

    #[tokio::test]
    async fn packwizignore_em_utf16_recusa_a_gravacao_dizendo_o_arquivo() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join(".packwizignore"), b"\xff\xfe/\0a\0").unwrap();
        let mut tx = PackTransaction::new(root.to_path_buf());
        tx.write("a.txt", b"novo".to_vec()).unwrap();
        let error = tx.commit_without_refresh().await.unwrap_err();
        assert_eq!(error.code, Code::InvalidPack);
        assert!(error.detail.contains(".packwizignore"), "{}", error.detail);
        assert!(error.detail.contains("UTF-16"), "{}", error.detail);
        assert!(!root.join("a.txt").exists());
    }

    /// O nome que [`set_aside`] dá é escolhido aqui e reconhecido na `warden-core`: este teste
    /// prende um lado ao outro.
    #[tokio::test]
    async fn arquivo_grande_que_nao_voltou_sobrevive_a_limpeza_de_sobras() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let bytes = write_large(&root.join("grande.dat"));
        let mut tx = PackTransaction::new(root.to_path_buf());
        tx.delete("grande.dat").unwrap();
        tx.fail_after = Some(1);
        let _armed = fault::arm("pack_transaction.return_large");
        tx.commit_without_refresh().await.unwrap_err();
        let kept = temporaries(root);
        assert_eq!(kept.len(), 1, "{kept:?}");

        warden_core::remove_temp_files(root).unwrap();

        assert_eq!(temporaries(root), kept, "a limpeza apagou a única cópia");
        assert!(has_bytes(&root.join(&kept[0]), &bytes));
    }

    #[tokio::test]
    async fn cancelar_com_arquivo_que_nao_voltou_sai_como_erro_com_o_caminho() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let cli = packwiz_at(std::env::current_exe().unwrap(), root);
        let cancel = CancellationToken::new();
        cancel.cancel();
        let tx = change_a_txt(root);
        // Duas gravações e duas restaurações de três arquivos, mais o arquivo de opções do
        // packwiz, criado no primeiro `refresh`: a última é a volta do `a.txt`.
        let _armed = fault::arm_after("atomic_write.before_write", 8);
        let error = tx.commit(&cli, &cancel).await.unwrap_err();
        assert_eq!(fault::hits("atomic_write.before_write"), 9);
        assert_eq!(error.code(), DomainCode::Domain(Code::Internal));
        let detail = error.detail().unwrap();
        assert!(
            detail.starts_with("não foi possível desfazer: a.txt\n"),
            "{detail}"
        );
    }
}
