//! Cópia de staging do pack (ARCHITECTURE §6.1): validação, `curseforge add` e exportações
//! rodam numa cópia, nunca na pasta do pack (o packwiz sobrescreve arquivos em silêncio e as
//! exportações reescrevem o índice).
//!
//! A cópia leva todos os arquivos do pack, menos a pasta `.git` (o packwiz sempre a ignora e
//! ela pode ser grande). Não filtra pelo `.packwizignore`: assim o refresh na cópia vê
//! exatamente o que veria no original, mesmo que a leitura do ignore pelo Warden divergisse.
//! O `curseforge add` não faz refresh nem lê o resto: para ele, [`Staging::for_add`] copia só o
//! `pack.toml`, o índice e os metafiles.
//! Links simbólicos e junções são recusados (ARCHITECTURE §6.2): seguir um deles copiaria
//! arquivos de fora do pack.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use warden_core::CancellationToken;
use warden_packwiz::hash::hash_reader;
use warden_packwiz::{
    HashFormat, PACK_FILE, PackIndex, PackManifest, check_relative_path, clean_path,
};

use crate::error::{Error, Result};

/// Pasta que nunca é copiada nem comparada.
pub const SKIPPED_DIR: &str = ".git";

/// Uma cópia do pack numa pasta temporária, apagada no `Drop`.
#[derive(Debug)]
pub struct Staging {
    root: PathBuf,
    files: usize,
}

impl Staging {
    /// Copia o pack de `source` para `dest` (por exemplo `AppPaths::staging_dir(operação)`).
    /// `dest` não pode existir com conteúdo; é criada se faltar.
    ///
    /// Erros: [`Error::LinkInPack`] se o pack tiver link simbólico ou junção; [`Error::Io`]
    /// em falha de disco (a cópia parcial é apagada).
    pub fn copy_from(source: &Path, dest: &Path) -> Result<Self> {
        let mut staging = Self::create(dest)?;
        for file in list_files(source)? {
            staging.add(&file)?;
        }
        Ok(staging)
    }

    /// Como [`Self::copy_from`], só com o que o `curseforge add` lê: `pack.toml`, o índice e os
    /// metafiles do índice (o packwiz consulta os itens já presentes para não procurar de novo
    /// as dependências). Num pack grande são centenas de arquivos pequenos, no lugar de todas as
    /// configs e jars. Metafile listado que não existe no disco fica de fora.
    ///
    /// Se o `pack.toml` ou o índice não puderem ser entendidos, copia o pack inteiro: quem
    /// explica o defeito é o packwiz.
    ///
    /// Bloqueia a thread. `cancel` é conferido antes de cada arquivo.
    ///
    /// Erros: os de [`Self::copy_from`] (link só no que é copiado) e [`Error::Cancelled`]; em
    /// todos, a cópia parcial é apagada.
    pub fn for_add(source: &Path, dest: &Path, cancel: &CancellationToken) -> Result<Self> {
        let mut staging = Self::create(dest)?;
        let files = match files_for_add(source)? {
            Some(files) => files,
            None => list_files(source)?,
        };
        for file in files {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled {
                    command: "curseforge add",
                });
            }
            staging.add(&file)?;
        }
        Ok(staging)
    }

    /// Prepara a pasta vazia da cópia. A partir daqui ela é nossa: o `Drop` apaga a cópia
    /// parcial em caso de erro.
    fn create(dest: &Path) -> Result<Self> {
        if fs::read_dir(dest).is_ok_and(|mut entries| entries.next().is_some()) {
            return Err(Error::io(
                "usar como staging",
                dest,
                io::Error::new(io::ErrorKind::AlreadyExists, "a pasta já tem arquivos"),
            ));
        }
        fs::create_dir_all(dest).map_err(|source| Error::io("criar", dest, source))?;
        Ok(Self {
            root: dest.to_path_buf(),
            files: 0,
        })
    }

    /// Copia um arquivo do pack.
    fn add(&mut self, file: &PackFile) -> Result<()> {
        let target = self.root.join(&file.relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|source| Error::io("criar", parent, source))?;
        }
        match fs::copy(&file.path, &target) {
            Ok(_) => self.files += 1,
            // Sumiu entre a listagem e a cópia (outro programa apagou): não existe mais
            // no pack, então também não existe na cópia.
            Err(error) if error.kind() == io::ErrorKind::NotFound && !file.path.exists() => {}
            Err(source) => return Err(Error::io("copiar", &file.path, source)),
        }
        Ok(())
    }

    /// A pasta da cópia (a "pasta do pack" para o packwiz).
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.root
    }

    /// Quantos arquivos foram copiados.
    #[must_use]
    pub fn file_count(&self) -> usize {
        self.files
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        // Melhor esforço: um antivírus pode segurar um arquivo por um instante; o que sobrar
        // fica na pasta de staging, que o app limpa ao iniciar.
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Um arquivo do pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackFile {
    /// Caminho relativo à pasta do pack, com `/`.
    pub relative: String,
    /// Caminho completo.
    pub path: PathBuf,
}

/// O que o `curseforge add` lê do pack em `root` ([`Staging::for_add`]). `None` se o
/// `pack.toml` ou o índice faltam ou não puderem ser entendidos.
fn files_for_add(root: &Path) -> Result<Option<Vec<PackFile>>> {
    let Some(manifest_file) = find_file(root, PACK_FILE)? else {
        return Ok(None);
    };
    let Some(manifest) =
        read_text(&manifest_file)?.and_then(|text| PackManifest::parse(&text).ok())
    else {
        return Ok(None);
    };
    let Some(index_file) = find_file(root, &manifest.value.index.file)? else {
        return Ok(None);
    };
    let Some(index) = read_text(&index_file)?.and_then(|text| PackIndex::parse(&text).ok()) else {
        return Ok(None);
    };
    // Os caminhos do índice são relativos à pasta dele.
    let index_dir = index_file
        .relative
        .rsplit_once('/')
        .map_or("", |(dir, _)| dir)
        .to_owned();
    let mut files = vec![manifest_file, index_file];
    for metafile in index.value.metafiles() {
        let relative = if index_dir.is_empty() {
            metafile
        } else {
            format!("{index_dir}/{metafile}")
        };
        files.extend(find_file(root, &relative)?);
    }
    Ok(Some(files))
}

/// O texto de um arquivo; `None` se ele sumiu ou não é UTF-8.
fn read_text(file: &PackFile) -> Result<Option<String>> {
    match fs::read_to_string(&file.path) {
        Ok(text) => Ok(Some(text)),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::InvalidData
            ) =>
        {
            Ok(None)
        }
        Err(source) => Err(Error::io("ler", &file.path, source)),
    }
}

/// O arquivo do pack em `relative` (com `/`, como no índice). `None` se ele não existe ou se o
/// caminho sai do pack.
///
/// Erros: [`Error::LinkInPack`] se o arquivo ou uma pasta do caminho for link simbólico ou
/// junção; [`Error::Io`] se não puder ser lido.
fn find_file(root: &Path, relative: &str) -> Result<Option<PackFile>> {
    let relative = clean_path(relative);
    if check_relative_path(&relative).is_err() {
        return Ok(None);
    }
    let mut path = root.to_path_buf();
    let mut walked = String::new();
    let mut is_file = false;
    for part in relative.split('/') {
        path.push(part);
        if !walked.is_empty() {
            walked.push('/');
        }
        walked.push_str(part);
        let kind = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata.file_type(),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                return Ok(None);
            }
            Err(source) => return Err(Error::io("ler", &path, source)),
        };
        if kind.is_symlink() {
            return Err(Error::LinkInPack { path: walked });
        }
        is_file = kind.is_file();
    }
    Ok(is_file.then_some(PackFile { relative, path }))
}

/// Todos os arquivos de `root`, recursivamente, menos `.git`, em ordem de caminho.
///
/// Erros: [`Error::LinkInPack`] em link simbólico ou junção; [`Error::Io`] se uma pasta não
/// puder ser lida.
pub fn list_files(root: &Path) -> Result<Vec<PackFile>> {
    let mut files = Vec::new();
    let mut pending = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = pending.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            // Uma subpasta que sumiu durante a varredura não tem mais arquivos.
            Err(error) if error.kind() == io::ErrorKind::NotFound && !prefix.is_empty() => {
                continue;
            }
            Err(source) => return Err(Error::io("listar", &dir, source)),
        };
        for entry in entries {
            let entry = entry.map_err(|source| Error::io("listar", &dir, source))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let relative = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            let path = entry.path();
            let kind = match fs::symlink_metadata(&path) {
                Ok(metadata) => metadata.file_type(),
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(source) => return Err(Error::io("ler", &path, source)),
            };
            if kind.is_symlink() {
                return Err(Error::LinkInPack { path: relative });
            }
            if kind.is_dir() {
                if prefix.is_empty() && name == SKIPPED_DIR {
                    continue;
                }
                pending.push((path, relative));
            } else if kind.is_file() {
                files.push(PackFile { relative, path });
            }
        }
    }
    files.sort_by(|a, b| a.relative.cmp(&b.relative));
    Ok(files)
}

/// SHA-256 de cada arquivo de `root` (menos `.git`), por caminho relativo. `filter` escolhe
/// quais arquivos entram.
pub fn snapshot(root: &Path, filter: impl Fn(&str) -> bool) -> Result<BTreeMap<String, String>> {
    let mut hashes = BTreeMap::new();
    for file in list_files(root)? {
        if !filter(&file.relative) {
            continue;
        }
        let mut reader = match fs::File::open(&file.path) {
            Ok(reader) => reader,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(source) => return Err(Error::io("ler", &file.path, source)),
        };
        let hash = hash_reader(HashFormat::Sha256, &mut reader)
            .map_err(|source| Error::io("ler", &file.path, source))?;
        hashes.insert(file.relative, hash);
    }
    Ok(hashes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, path: &str, text: &str) {
        let full = root.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }

    #[test]
    fn copia_tudo_menos_git_e_apaga_no_fim() {
        let temp = tempfile::tempdir().unwrap();
        let pack = temp.path().join("pack");
        write(&pack, "pack.toml", "name = \"x\"\n");
        write(&pack, "mods/a.pw.toml", "a\n");
        write(&pack, "config/sub/b.txt", "b\n");
        write(&pack, ".git/HEAD", "ref\n");
        write(&pack, "kubejs/.git/x", "dentro de subpasta é copiado\n");
        let dest = temp.path().join("staging");
        let staging = Staging::copy_from(&pack, &dest).unwrap();
        assert_eq!(staging.file_count(), 4);
        let copied: Vec<String> = list_files(staging.path())
            .unwrap()
            .into_iter()
            .map(|file| file.relative)
            .collect();
        assert_eq!(
            copied,
            [
                "config/sub/b.txt",
                "kubejs/.git/x",
                "mods/a.pw.toml",
                "pack.toml"
            ]
        );
        assert_eq!(
            fs::read_to_string(dest.join("config/sub/b.txt")).unwrap(),
            "b\n"
        );
        drop(staging);
        assert!(!dest.exists());
        assert!(pack.join(".git/HEAD").exists());
    }

    fn relatives(staging: &Staging) -> Vec<String> {
        list_files(staging.path())
            .unwrap()
            .into_iter()
            .map(|file| file.relative)
            .collect()
    }

    /// A cópia para o `curseforge add` leva só o que ele lê: `pack.toml`, índice e metafiles
    /// do índice.
    #[test]
    fn copia_para_adicionar_leva_so_o_que_o_comando_le() {
        let temp = tempfile::tempdir().unwrap();
        let pack = temp.path().join("pack");
        write(&pack, "pack.toml", "name = \"x\"\n");
        write(
            &pack,
            "index.toml",
            "[[files]]\nfile = \"mods/a.pw.toml\"\nmetafile = true\n\n\
             [[files]]\nfile = \"mods/sumiu.pw.toml\"\nmetafile = true\n\n\
             [[files]]\nfile = \"../fora.pw.toml\"\nmetafile = true\n\n\
             [[files]]\nfile = \"config/grande.bin\"\n",
        );
        write(&pack, "mods/a.pw.toml", "a\n");
        write(&pack, "mods/local.jar", "jar\n");
        write(&pack, "config/grande.bin", "b\n");
        write(temp.path(), "fora.pw.toml", "fora do pack\n");
        let dest = temp.path().join("copias/staging");
        let staging = Staging::for_add(&pack, &dest, &CancellationToken::new()).unwrap();
        assert_eq!(
            relatives(&staging),
            ["index.toml", "mods/a.pw.toml", "pack.toml"]
        );
        assert_eq!(staging.file_count(), 3);
        assert_eq!(
            fs::read_to_string(dest.join("mods/a.pw.toml")).unwrap(),
            "a\n"
        );
        assert!(!temp.path().join("copias/fora.pw.toml").exists());
        drop(staging);
        assert!(!dest.exists());
    }

    /// Os caminhos do índice são relativos à pasta dele, que pode não ser a do pack.
    #[test]
    fn copia_para_adicionar_com_o_indice_em_subpasta() {
        let temp = tempfile::tempdir().unwrap();
        let pack = temp.path().join("pack");
        write(
            &pack,
            "pack.toml",
            "name = \"x\"\n\n[index]\nfile = \"meta/indice.toml\"\n",
        );
        write(
            &pack,
            "meta/indice.toml",
            "[[files]]\nfile = \"mods/a.pw.toml\"\nmetafile = true\n\n\
             [[files]]\nfile = \"../mods/b.pw.toml\"\nmetafile = true\n",
        );
        write(&pack, "meta/mods/a.pw.toml", "a\n");
        write(&pack, "mods/a.pw.toml", "fora do índice\n");
        write(&pack, "mods/b.pw.toml", "b\n");
        let dest = temp.path().join("staging");
        let staging = Staging::for_add(&pack, &dest, &CancellationToken::new()).unwrap();
        assert_eq!(
            relatives(&staging),
            [
                "meta/indice.toml",
                "meta/mods/a.pw.toml",
                "mods/b.pw.toml",
                "pack.toml"
            ]
        );
    }

    /// Pack que o Warden não entende: a cópia é a inteira, e o packwiz dá o erro dele.
    #[test]
    fn copia_para_adicionar_de_pack_ilegivel_leva_tudo() {
        for (name, manifest, index) in [
            ("pack.toml inválido", "name = ", Some("")),
            ("índice inválido", "name = \"x\"\n", Some("[[files")),
            ("índice ausente", "name = \"x\"\n", None),
            (
                "índice fora do pack",
                "name = \"x\"\n\n[index]\nfile = \"../index.toml\"\n",
                None,
            ),
        ] {
            let temp = tempfile::tempdir().unwrap();
            let pack = temp.path().join("pack");
            write(&pack, "pack.toml", manifest);
            if let Some(index) = index {
                write(&pack, "index.toml", index);
            }
            write(&pack, "config/a.txt", "a\n");
            let dest = temp.path().join("staging");
            let staging = Staging::for_add(&pack, &dest, &CancellationToken::new()).unwrap();
            assert_eq!(
                staging.file_count(),
                list_files(&pack).unwrap().len(),
                "{name}"
            );
        }
    }

    #[test]
    fn copia_para_adicionar_cancelada_nao_deixa_nada() {
        let temp = tempfile::tempdir().unwrap();
        let pack = temp.path().join("pack");
        write(&pack, "pack.toml", "name = \"x\"\n");
        write(&pack, "index.toml", "");
        let dest = temp.path().join("staging");
        let cancel = CancellationToken::new();
        cancel.cancel();
        let error = Staging::for_add(&pack, &dest, &cancel).unwrap_err();
        assert!(matches!(error, Error::Cancelled { .. }), "{error}");
        assert!(!dest.exists());
    }

    #[test]
    fn staging_ocupado_e_recusado() {
        let temp = tempfile::tempdir().unwrap();
        let pack = temp.path().join("pack");
        write(&pack, "pack.toml", "x\n");
        let dest = temp.path().join("staging");
        write(&dest, "outro.txt", "y\n");
        let error = Staging::copy_from(&pack, &dest).unwrap_err();
        assert!(matches!(error, Error::Io { .. }), "{error}");
        // O conteúdo de quem já estava lá não é apagado.
        assert!(dest.join("outro.txt").exists());
    }

    #[test]
    fn pack_inexistente_e_erro_de_disco() {
        let temp = tempfile::tempdir().unwrap();
        let error =
            Staging::copy_from(&temp.path().join("nada"), &temp.path().join("s")).unwrap_err();
        assert!(matches!(error, Error::Io { .. }), "{error}");
        assert!(!temp.path().join("s").exists());
    }

    #[test]
    fn snapshot_com_filtro() {
        let temp = tempfile::tempdir().unwrap();
        write(temp.path(), "mods/a.pw.toml", "a");
        write(temp.path(), "config/b.txt", "b");
        let all = snapshot(temp.path(), |_| true).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(
            all["config/b.txt"],
            "3e23e8160039594a33894f6564e1b1348bbd7a0088d42c4acb73eeaed59c009d"
        );
        let metafiles = snapshot(temp.path(), |path| path.ends_with(".pw.toml")).unwrap();
        assert_eq!(metafiles.keys().collect::<Vec<_>>(), ["mods/a.pw.toml"]);
    }

    #[cfg(windows)]
    #[test]
    fn juncao_no_pack_e_recusada() {
        let temp = tempfile::tempdir().unwrap();
        let pack = temp.path().join("pack");
        write(&pack, "pack.toml", "x\n");
        let outside = temp.path().join("fora");
        write(&outside, "segredo.txt", "s\n");
        junction::create(&outside, pack.join("config")).unwrap();
        let error = Staging::copy_from(&pack, &temp.path().join("s")).unwrap_err();
        assert!(
            matches!(&error, Error::LinkInPack { path } if path == "config"),
            "{error}"
        );
        assert!(!temp.path().join("s").exists());
    }

    #[cfg(unix)]
    #[test]
    fn link_simbolico_no_pack_e_recusado() {
        let temp = tempfile::tempdir().unwrap();
        let pack = temp.path().join("pack");
        write(&pack, "pack.toml", "x\n");
        write(temp.path(), "fora.txt", "s\n");
        std::os::unix::fs::symlink(temp.path().join("fora.txt"), pack.join("link.txt")).unwrap();
        let error = Staging::copy_from(&pack, &temp.path().join("s")).unwrap_err();
        assert!(matches!(&error, Error::LinkInPack { path } if path == "link.txt"));
    }

    /// Um metafile (ou a pasta dele) que é link não é seguido; um link que o comando não lê
    /// não impede a cópia.
    #[cfg(unix)]
    #[test]
    fn copia_para_adicionar_recusa_link_simbolico_no_que_le() {
        let temp = tempfile::tempdir().unwrap();
        let pack = temp.path().join("pack");
        write(&pack, "pack.toml", "name = \"x\"\n");
        write(&pack, "index.toml", "");
        write(temp.path(), "fora/a.pw.toml", "s\n");
        std::os::unix::fs::symlink(temp.path().join("fora"), pack.join("mods")).unwrap();
        let copy = || {
            Staging::for_add(
                &pack,
                &temp.path().join("staging"),
                &CancellationToken::new(),
            )
        };
        assert_eq!(relatives(&copy().unwrap()), ["index.toml", "pack.toml"]);
        write(
            &pack,
            "index.toml",
            "[[files]]\nfile = \"mods/a.pw.toml\"\nmetafile = true\n",
        );
        let error = copy().unwrap_err();
        assert!(
            matches!(&error, Error::LinkInPack { path } if path == "mods"),
            "{error}"
        );
        assert!(!temp.path().join("staging").exists());
    }
}
