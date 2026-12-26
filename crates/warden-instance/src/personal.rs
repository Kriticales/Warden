//! Configs pessoais (ADR-0067; SPEC T12 e T15): preferências de quem testa o pack, que ficam só
//! neste computador.
//!
//! O `options.txt` (vídeo, som, teclas, idioma) e parentes são de quem joga, não do pack: cada
//! jogador tem o seu. Por isso o Warden os guarda nos próprios dados, por pack
//! (`<dados>/personal/<pack-id>/`), e:
//!
//! - [`PersonalConfigs::sync`] põe a cópia guardada na instância de teste em todo teste, mesmo
//!   depois de a instância ser apagada. Se a instância mudou desde a última vez (a pessoa colou
//!   o arquivo dela, ou o Warden caiu com o jogo aberto), é a cópia que se atualiza;
//! - [`PersonalConfigs::save_from`] guarda o que o jogo deixou na instância quando ele fecha,
//!   menos o arquivo vazio ou cortado (o jogo parou no meio da gravação);
//! - a materialização nunca escreve, apaga nem pede revisão desses caminhos
//!   ([`crate::MaterializeOptions::personal`]) e a captura nunca os mostra como candidatos ao
//!   pack.
//!
//! A lista começa com [`DEFAULT_PERSONAL`]; "Marcar como pessoal" acrescenta um caminho e
//! "Deixar de ser pessoal" tira (inclusive um dos padrões). As escolhas ficam em
//! `personal.json`; as cópias, em `files/<caminho>`; a última cópia que perdeu para uma instância
//! mais nova, em `previous/<caminho>`. O que cada instância tinha na última vez que
//! ficou igual à cópia está no `state/` dela ([`SYNC_FILE`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use warden_core::{atomic_write, resolve_inside};

use crate::baseline::sha256_hex;
use crate::error::Error;
use crate::materialize::InstanceDirs;

/// As escolhas (`personal.json`).
pub const PERSONAL_FILE: &str = "personal.json";

/// As cópias guardadas, pelo caminho na instância.
pub const PERSONAL_FILES_DIR: &str = "files";

/// A última cópia de cada config que duas instâncias mudaram e que perdeu para a outra.
const PREVIOUS_DIR: &str = "previous";

/// Versão do formato de `personal.json`.
const PERSONAL_SCHEMA: u32 = 1;

/// O registro da última sincronização, no `state/` da instância. Fica lá, e não ao lado das
/// cópias, porque elas são do pack e o pack tem mais de uma instância ("Testar como o jogador
/// recebe" usa uma limpa).
const SYNC_FILE: &str = "personal-sync.json";

/// Versão do formato de [`SYNC_FILE`].
const SYNC_SCHEMA: u32 = 1;

/// O arquivo de opções do jogo.
const OPTIONS: &str = "options.txt";

/// A opção que o Warden grava sozinho para o Quick Play (`warden_launcher::quick_play`).
const ONBOARD_ACCESSIBILITY: &[u8] = b"onboardAccessibility";

/// Preferências pessoais conhecidas: as opções do jogo (vídeo, som, teclas), as do `OptiFine`
/// e dos shaders, e o minimapa e o mapa do Xaero (zoom, tamanho, pontos marcados).
pub const DEFAULT_PERSONAL: [&str; 5] = [
    "options.txt",
    "optionsof.txt",
    "optionsshaders.txt",
    "config/xaerominimap.txt",
    "config/xaeroworldmap.txt",
];

/// O que a pessoa mudou na lista padrão.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Choices {
    schema_version: u32,
    /// Marcados como pessoais por quem testa.
    #[serde(default)]
    added: BTreeSet<String>,
    /// Padrões que deixaram de ser pessoais.
    #[serde(default)]
    removed: BTreeSet<String>,
}

/// O SHA-256 de cada config pessoal na última vez que a instância e a cópia guardada ficaram
/// iguais ([`SYNC_FILE`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Synced {
    schema_version: u32,
    #[serde(default)]
    files: BTreeMap<String, String>,
}

impl Synced {
    /// Lê de `state_dir`. Sem arquivo, ilegível ou de versão mais nova: vazio (a cópia guardada
    /// volta para a instância).
    fn load(state_dir: &Path) -> Result<Self, Error> {
        let Some(bytes) = read_optional(&state_dir.join(SYNC_FILE), &format!("state/{SYNC_FILE}"))?
        else {
            return Ok(Self::default());
        };
        match serde_json::from_slice::<Self>(&bytes) {
            Ok(synced) if synced.schema_version <= SYNC_SCHEMA => Ok(synced),
            Ok(synced) => {
                tracing::warn!(
                    versao = synced.schema_version,
                    "registro das configs pessoais de versão mais nova; vale a cópia guardada"
                );
                Ok(Self::default())
            }
            Err(error) => {
                tracing::warn!(%error, "registro das configs pessoais ilegível; vale a cópia guardada");
                Ok(Self::default())
            }
        }
    }

    /// Grava em `state_dir` se mudou.
    fn save(mut self, state_dir: &Path) -> Result<(), Error> {
        self.schema_version = SYNC_SCHEMA;
        let shown = format!("state/{SYNC_FILE}");
        let path = state_dir.join(SYNC_FILE);
        let mut bytes = serde_json::to_vec_pretty(&self).map_err(|error| {
            Error::Internal(format!("registro das configs pessoais em JSON: {error}"))
        })?;
        bytes.push(b'\n');
        if read_optional(&path, &shown)?.as_deref() == Some(bytes.as_slice()) {
            return Ok(());
        }
        fs::create_dir_all(state_dir).map_err(|e| Error::io("criar a pasta", state_dir, e))?;
        atomic_write(&path, &bytes)?;
        Ok(())
    }

    fn set(&mut self, path: &str, bytes: &[u8]) {
        self.files.insert(path.to_owned(), sha256_hex(bytes));
    }

    /// Se a instância mudou desde o registro. Sem registro, não dá para saber: `false`.
    fn changed_since(&self, path: &str, current: &[u8]) -> bool {
        self.files
            .get(path)
            .is_some_and(|last| *last != sha256_hex(current))
    }
}

/// O que a sincronização fez ([`PersonalConfigs::sync`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PersonalSync {
    /// Caminhos gravados na instância, a partir da cópia guardada.
    pub restored: Vec<String>,
    /// Caminhos em que a instância era a mais nova e a cópia guardada se atualizou.
    pub saved: Vec<String>,
}

/// Se o arquivo da instância pode substituir a cópia guardada: uma queda do computador, ou o jogo
/// parado enquanto grava, deixa arquivos vazios, com bytes zero ou cortados, e o Quick Play cria
/// um `options.txt` só com a linha dele. Não exige UTF-8: o Minecraft antigo grava na codificação
/// do Windows.
fn is_intact(path: &str, current: &[u8], copy: &[u8]) -> bool {
    if current
        .iter()
        .all(|byte| *byte == 0 || byte.is_ascii_whitespace())
    {
        return false;
    }
    if path != OPTIONS {
        return true;
    }
    // O jogo termina o arquivo com fim de linha: sem ele e menor que a cópia, foi cortado.
    let cut = !current.ends_with(b"\n") && current.len() < copy.len();
    let has_option = current.split(|byte| *byte == b'\n').any(|line| {
        line.iter()
            .position(|byte| *byte == b':')
            .and_then(|colon| line.get(..colon))
            .is_some_and(|key| !key.is_empty() && key != ONBOARD_ACCESSIBILITY)
    });
    has_option && !cut && !current.contains(&0)
}

/// As configs pessoais de um pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonalConfigs {
    dir: PathBuf,
    choices: Choices,
}

/// Caminho para mensagens: relativo à pasta das configs pessoais.
fn shown(relative: &str) -> String {
    format!("configs pessoais/{relative}")
}

/// Caminho relativo com `/`, sem `./` no começo. Vazio, absoluto ou com `..`: erro.
fn normalized(path: &str) -> Result<String, Error> {
    let clean = path.replace('\\', "/");
    let clean = clean.trim_start_matches("./");
    // Confere o caminho (absoluto, `..`, vazio) do mesmo jeito que o resto do app.
    resolve_inside(Path::new("."), clean)?;
    Ok(clean.to_owned())
}

/// Grava criando a pasta antes.
fn write_creating(path: &Path, bytes: &[u8], relative: &str) -> Result<(), Error> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| Error::io("criar a pasta", shown(relative), e))?;
    }
    atomic_write(path, bytes)?;
    Ok(())
}

/// Lê um arquivo; `None` se não existe.
fn read_optional(path: &Path, relative: &str) -> Result<Option<Vec<u8>>, Error> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::io("ler", relative.to_owned(), error)),
    }
}

impl PersonalConfigs {
    /// Lê as escolhas de `dir` (`<dados>/personal/<pack-id>`). Sem arquivo, ou ilegível: só
    /// os padrões (com aviso no registro, no segundo caso).
    pub fn load(dir: &Path) -> Result<Self, Error> {
        let file = dir.join(PERSONAL_FILE);
        let choices = match read_optional(&file, &shown(PERSONAL_FILE))? {
            None => Choices::default(),
            Some(bytes) => match serde_json::from_slice::<Choices>(&bytes) {
                Ok(choices) if choices.schema_version <= PERSONAL_SCHEMA => choices,
                Ok(_) => Choices::default(),
                Err(error) => {
                    tracing::warn!(%error, "configs pessoais ilegíveis; valem os padrões");
                    Choices::default()
                }
            },
        };
        Ok(Self {
            dir: dir.to_path_buf(),
            choices,
        })
    }

    /// Os caminhos pessoais (relativos à pasta do jogo, com `/`).
    #[must_use]
    pub fn paths(&self) -> BTreeSet<String> {
        DEFAULT_PERSONAL
            .iter()
            .map(|path| (*path).to_owned())
            .filter(|path| !self.choices.removed.contains(path))
            .chain(self.choices.added.iter().cloned())
            .collect()
    }

    /// Se o caminho é pessoal.
    #[must_use]
    pub fn contains(&self, path: &str) -> bool {
        self.paths().contains(path)
    }

    /// Se o caminho é um dos padrões ([`DEFAULT_PERSONAL`]).
    #[must_use]
    pub fn is_default(path: &str) -> bool {
        DEFAULT_PERSONAL.contains(&path)
    }

    /// Se `path` pode ter sido pessoal e deixado de ser na versão 1.1.2, que não o tirava do
    /// manifesto da instância. O que ela deixou para trás: o `personal.json`, que só existe se
    /// alguém marcou ou desmarcou um arquivo, e a pasta onde ficava a cópia guardada. A pasta
    /// serve a todas as configs dela: a resposta pode ser `true` para uma que nunca foi pessoal.
    #[must_use]
    pub fn left_traces_of(&self, path: &str) -> bool {
        // Sem conseguir olhar, vale que há rastro: o engano só deixa um arquivo a mais no teste.
        let there = |place: &Path| place.try_exists().unwrap_or(true);
        !self.contains(path)
            && there(&self.dir.join(PERSONAL_FILE))
            && self
                .copy_path(path)
                .is_ok_and(|copy| copy.parent().is_some_and(there))
    }

    fn save_choices(&self) -> Result<(), Error> {
        let mut choices = self.choices.clone();
        choices.schema_version = PERSONAL_SCHEMA;
        let mut bytes = serde_json::to_vec_pretty(&choices)
            .map_err(|error| Error::Internal(format!("configs pessoais em JSON: {error}")))?;
        bytes.push(b'\n');
        write_creating(&self.dir.join(PERSONAL_FILE), &bytes, PERSONAL_FILE)
    }

    fn copy_path(&self, relative: &str) -> Result<PathBuf, Error> {
        Ok(resolve_inside(
            &self.dir.join(PERSONAL_FILES_DIR),
            relative,
        )?)
    }

    /// Marca `path` como pessoal ("Marcar como pessoal"). Devolve `false` se já era.
    pub fn mark(&mut self, path: &str) -> Result<bool, Error> {
        let path = normalized(path)?;
        if self.contains(&path) {
            return Ok(false);
        }
        if !self.choices.removed.remove(&path) {
            self.choices.added.insert(path);
        }
        self.save_choices()?;
        Ok(true)
    }

    /// Tira `path` das pessoais ("Deixar de ser pessoal") e apaga a cópia guardada. O arquivo
    /// da instância fica onde está. Devolve `false` se não era pessoal.
    pub fn unmark(&mut self, path: &str) -> Result<bool, Error> {
        let path = normalized(path)?;
        if !self.contains(&path) {
            return Ok(false);
        }
        if !self.choices.added.remove(&path) {
            self.choices.removed.insert(path.clone());
        }
        self.save_choices()?;
        let copy = self.copy_path(&path)?;
        match fs::remove_file(&copy) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(Error::io("apagar", shown(&path), error)),
        }
        Ok(true)
    }

    /// A cópia guardada de `path`, se houver.
    pub fn stored(&self, path: &str) -> Result<Option<Vec<u8>>, Error> {
        let path = normalized(path)?;
        read_optional(&self.copy_path(&path)?, &shown(&path))
    }

    /// Guarda `bytes` como a cópia de `path` (que precisa ser pessoal). Igual ao que já estava
    /// guardado: não grava e devolve `false`.
    pub fn store(&self, path: &str, bytes: &[u8]) -> Result<bool, Error> {
        let path = normalized(path)?;
        if !self.contains(&path) {
            return Err(Error::Internal(format!("{path} não é uma config pessoal")));
        }
        let copy = self.copy_path(&path)?;
        if read_optional(&copy, &shown(&path))?.as_deref() == Some(bytes) {
            return Ok(false);
        }
        write_creating(&copy, bytes, &path)?;
        Ok(true)
    }

    /// Guarda `bytes`, o conteúdo de `path` na `instance`, como a cópia, e registra que as duas
    /// estão iguais. Igual ao que já estava guardado: devolve `false`.
    pub fn store_from(
        &self,
        instance: &InstanceDirs,
        path: &str,
        bytes: &[u8],
    ) -> Result<bool, Error> {
        let path = normalized(path)?;
        let changed = self.store(&path, bytes)?;
        let mut synced = Synced::load(&instance.state_dir)?;
        synced.set(&path, bytes);
        synced.save(&instance.state_dir)?;
        Ok(changed)
    }

    /// Guarda em [`PREVIOUS_DIR`] a cópia de `path` que vai ser substituída, no lugar da anterior.
    fn set_previous_aside(&self, path: &str, copy: &[u8]) -> Result<(), Error> {
        let relative = format!("{PREVIOUS_DIR}/{path}");
        write_creating(&resolve_inside(&self.dir, &relative)?, copy, &relative)?;
        tracing::warn!(
            caminho = %path,
            anterior = %relative,
            "config pessoal mudada em dois testes; vale a deste, e a outra ficou guardada"
        );
        Ok(())
    }

    /// Guarda as configs pessoais que estão na `instance`, quando o jogo fecha. Devolve os
    /// caminhos que mudaram na cópia guardada. Um arquivo que o jogo deixou vazio ou
    /// cortado não substitui a cópia nem entra no registro: a [`Self::sync`] do teste seguinte a
    /// devolve.
    pub fn save_from(&self, instance: &InstanceDirs) -> Result<Vec<String>, Error> {
        let mut synced = Synced::load(&instance.state_dir)?;
        let mut saved = Vec::new();
        for path in self.paths() {
            let full = resolve_inside(&instance.game_dir, &path)?;
            let Some(bytes) = read_optional(&full, &format!("instância/{path}"))? else {
                continue;
            };
            if let Some(copy) = self.stored(&path)?
                && copy != bytes
                && !is_intact(&path, &bytes, &copy)
            {
                tracing::warn!(
                    caminho = %path,
                    "config pessoal vazia ou cortada no fim do jogo; vale a cópia guardada"
                );
                continue;
            }
            synced.set(&path, &bytes);
            if self.store(&path, &bytes)? {
                saved.push(path);
            }
        }
        synced.save(&instance.state_dir)?;
        Ok(saved)
    }

    /// Deixa a `instance` e as cópias guardadas iguais, em todo teste. A cópia vai para a
    /// instância, menos quando a instância mudou desde a última vez que as duas ficaram iguais:
    /// aí ela é a mais nova, e a cópia guardada é que se atualiza. Se a cópia também mudou desde
    /// então, a que perde fica em [`PREVIOUS_DIR`]. O que não tem cópia guardada fica como está.
    pub fn sync(&self, instance: &InstanceDirs) -> Result<PersonalSync, Error> {
        let mut synced = Synced::load(&instance.state_dir)?;
        let mut report = PersonalSync::default();
        for path in self.paths() {
            let Some(copy) = self.stored(&path)? else {
                continue;
            };
            let full = resolve_inside(&instance.game_dir, &path)?;
            match read_optional(&full, &format!("instância/{path}"))? {
                Some(current) if current == copy => synced.set(&path, &copy),
                Some(current)
                    if synced.changed_since(&path, &current)
                        && is_intact(&path, &current, &copy) =>
                {
                    // Outra instância ("Testar como o jogador recebe") também a mudou.
                    if synced.changed_since(&path, &copy) {
                        self.set_previous_aside(&path, &copy)?;
                    }
                    self.store(&path, &current)?;
                    synced.set(&path, &current);
                    report.saved.push(path);
                }
                _ => {
                    write_creating(&full, &copy, &path)?;
                    synced.set(&path, &copy);
                    report.restored.push(path);
                }
            }
        }
        synced.save(&instance.state_dir)?;
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::temp_dir;

    fn sync(personal: &PersonalConfigs, dirs: &InstanceDirs) {
        personal.sync(dirs).unwrap();
    }

    fn save(personal: &PersonalConfigs, dirs: &InstanceDirs) {
        personal.save_from(dirs).unwrap();
    }

    #[test]
    fn padroes_e_escolhas() {
        let dir = temp_dir();
        let mut personal = PersonalConfigs::load(dir.path()).unwrap();
        assert!(personal.contains("options.txt"));
        assert!(personal.contains("config/xaerominimap.txt"));
        assert!(!personal.contains("config/jei/jei-client.ini"));

        assert!(personal.mark("config\\jei/jei-client.ini").unwrap());
        assert!(!personal.mark("config/jei/jei-client.ini").unwrap());
        assert!(personal.unmark("options.txt").unwrap());
        assert!(!personal.unmark("options.txt").unwrap());

        // As escolhas ficam gravadas.
        let again = PersonalConfigs::load(dir.path()).unwrap();
        assert!(again.contains("config/jei/jei-client.ini"));
        assert!(!again.contains("options.txt"));
        assert!(again.contains("optionsof.txt"));

        // Voltar a marcar um padrão tira a escolha, sem acrescentar.
        let mut again = again;
        assert!(again.mark("options.txt").unwrap());
        assert_eq!(again.choices.added.len(), 1);
        assert!(again.choices.removed.is_empty());
    }

    /// pa-28: o rastro é o `personal.json` com a pasta da cópia guardada, e só para o que não é
    /// pessoal agora.
    #[test]
    fn rastro_de_config_que_deixou_de_ser_pessoal() {
        let dir = temp_dir();
        let mut personal = PersonalConfigs::load(dir.path()).unwrap();
        // Uma pessoal padrão guardada cria a pasta sem ninguém ter marcado nada.
        personal
            .store("config/xaerominimap.txt", b"zoom:2\n")
            .unwrap();
        assert!(!personal.left_traces_of("config/create.toml"));

        personal.mark("kubejs/client_scripts/a.js").unwrap();
        personal.store("kubejs/client_scripts/a.js", b"1").unwrap();
        assert!(!personal.left_traces_of("kubejs/client_scripts/a.js"));
        personal.unmark("kubejs/client_scripts/a.js").unwrap();
        assert!(personal.left_traces_of("kubejs/client_scripts/a.js"));
        assert!(!personal.left_traces_of("kubejs/server_scripts/a.js"));
        assert!(!personal.left_traces_of("../fora.txt"));
    }

    #[test]
    fn caminho_fora_da_instancia_e_recusado() {
        let dir = temp_dir();
        let mut personal = PersonalConfigs::load(dir.path()).unwrap();
        assert!(personal.mark("../fora.txt").is_err());
        assert!(personal.mark("").is_err());
    }

    #[test]
    fn guarda_ao_fechar_e_devolve_em_todo_teste() {
        let dir = temp_dir();
        let game = dir.path().join("minecraft");
        let store = dir.path().join("personal");
        fs::create_dir_all(game.join("config")).unwrap();
        fs::write(game.join("options.txt"), "renderDistance:12\n").unwrap();
        fs::write(game.join("config/xaerominimap.txt"), "zoom:2\n").unwrap();
        fs::write(game.join("config/outra.toml"), "a = 1\n").unwrap();
        let personal = PersonalConfigs::load(&store).unwrap();

        let dirs = InstanceDirs {
            game_dir: game.clone(),
            state_dir: dir.path().join("state"),
        };
        let mut saved = personal.save_from(&dirs).unwrap();
        saved.sort();
        assert_eq!(saved, ["config/xaerominimap.txt", "options.txt"]);
        // Sem mudança, nada é regravado.
        assert!(personal.save_from(&dirs).unwrap().is_empty());
        assert_eq!(
            personal.stored("options.txt").unwrap().as_deref(),
            Some(&b"renderDistance:12\n"[..])
        );
        assert_eq!(personal.stored("config/outra.toml").unwrap(), None);

        // A instância foi apagada: o próximo teste devolve a cópia.
        fs::remove_dir_all(&game).unwrap();
        let report = personal.sync(&dirs).unwrap();
        assert_eq!(report.restored.len(), 2);
        assert!(report.saved.is_empty());
        assert_eq!(
            fs::read_to_string(game.join("options.txt")).unwrap(),
            "renderDistance:12\n"
        );
        assert_eq!(personal.sync(&dirs).unwrap(), PersonalSync::default());
    }

    #[test]
    fn deixar_de_ser_pessoal_apaga_a_copia_e_mantem_a_instancia() {
        let dir = temp_dir();
        let (mut personal, dirs) = played(dir.path(), "lang:pt_br\n");
        personal.unmark("options.txt").unwrap();
        assert_eq!(personal.stored("options.txt").unwrap(), None);
        assert_eq!(in_test(&dirs), "lang:pt_br\n");
        assert!(personal.store("options.txt", b"x").is_err());
    }

    /// Uma instância com o `options.txt` dado, já guardado e sincronizado (o fim de um teste).
    fn played(root: &Path, options: &str) -> (PersonalConfigs, InstanceDirs) {
        let dirs = InstanceDirs {
            game_dir: root.join("minecraft"),
            state_dir: root.join("state"),
        };
        fs::create_dir_all(&dirs.game_dir).unwrap();
        fs::write(dirs.game_dir.join("options.txt"), options).unwrap();
        let personal = PersonalConfigs::load(&root.join("personal")).unwrap();
        save(&personal, &dirs);
        (personal, dirs)
    }

    fn in_test(dirs: &InstanceDirs) -> String {
        fs::read_to_string(dirs.game_dir.join("options.txt")).unwrap()
    }

    fn kept(personal: &PersonalConfigs) -> String {
        String::from_utf8(personal.stored("options.txt").unwrap().unwrap()).unwrap()
    }

    /// `instance-4`: arquivo colado na pasta de teste, ou teclas mudadas num teste em que o
    /// Warden caiu antes do fim.
    #[test]
    fn instancia_mais_nova_atualiza_a_copia() {
        let dir = temp_dir();
        let (personal, dirs) = played(dir.path(), "lang:pt_br\n");
        fs::write(dirs.game_dir.join("options.txt"), "lang:en_us\n").unwrap();

        sync(&personal, &dirs);
        assert_eq!(in_test(&dirs), "lang:en_us\n");
        assert_eq!(kept(&personal), "lang:en_us\n");

        // E a seguinte também: o registro acompanhou.
        fs::write(dirs.game_dir.join("options.txt"), "lang:fr_fr\n").unwrap();
        sync(&personal, &dirs);
        assert_eq!(kept(&personal), "lang:fr_fr\n");
    }

    /// Outra instância (o "Testar como o jogador recebe") atualizou a cópia: a instância normal
    /// está como o Warden a deixou, então é ela que está velha.
    #[test]
    fn copia_mais_nova_volta_para_a_instancia_que_ninguem_mudou() {
        let dir = temp_dir();
        let (personal, dirs) = played(dir.path(), "lang:pt_br\n");
        personal.store("options.txt", b"lang:en_us\n").unwrap();
        sync(&personal, &dirs);
        assert_eq!(in_test(&dirs), "lang:en_us\n");
        // A volta também entra no registro.
        personal.store("options.txt", b"lang:fr_fr\n").unwrap();
        sync(&personal, &dirs);
        assert_eq!(in_test(&dirs), "lang:fr_fr\n");
    }

    /// Sem registro (dados de versões antigas, instância recriada) ou com ele ilegível não dá
    /// para saber quem é a mais nova: a cópia volta.
    #[test]
    fn sem_registro_a_copia_volta() {
        let dir = temp_dir();
        let (personal, dirs) = played(dir.path(), "lang:pt_br\n");
        for broken in [
            None,
            Some("{ cortado"),
            Some(r#"{"schemaVersion":99,"files":{}}"#),
        ] {
            let _ = fs::remove_file(dirs.state_dir.join("personal-sync.json"));
            if let Some(text) = broken {
                fs::create_dir_all(&dirs.state_dir).unwrap();
                fs::write(dirs.state_dir.join("personal-sync.json"), text).unwrap();
            }
            fs::write(dirs.game_dir.join("options.txt"), "lang:en_us\n").unwrap();
            sync(&personal, &dirs);
            assert_eq!(in_test(&dirs), "lang:pt_br\n", "{broken:?}");
            assert_eq!(kept(&personal), "lang:pt_br\n", "{broken:?}");
        }
    }

    /// Arquivo estragado por uma queda, ou só com a linha que o Warden grava para o Quick Play:
    /// não é preferência de ninguém e não substitui a cópia.
    #[test]
    fn arquivo_estragado_nao_vira_a_copia() {
        const GOOD: &str = "version:3465\nlang:pt_br\nrenderDistance:12\n";
        let dir = temp_dir();
        let (personal, dirs) = played(dir.path(), GOOD);
        let broken: [&[u8]; 6] = [
            b"",
            b"\r\n",
            b"\0\0\0\0",
            b"version:3465\nlang:\0\0\0\0",
            b"version:3465\nlang:p",
            b"onboardAccessibility:false\n",
        ];
        for bytes in broken {
            fs::write(dirs.game_dir.join("options.txt"), bytes).unwrap();
            sync(&personal, &dirs);
            assert_eq!(in_test(&dirs), GOOD, "{bytes:?}");
            assert_eq!(kept(&personal), GOOD, "{bytes:?}");
        }
        // Versões antigas gravam na codificação do Windows: não ser UTF-8 não é estrago.
        let old = b"version:1343\nresourcePacks:[\"Portugu\xeas.zip\"]\n";
        fs::write(dirs.game_dir.join("options.txt"), old).unwrap();
        sync(&personal, &dirs);
        assert_eq!(
            personal.stored("options.txt").unwrap().as_deref(),
            Some(&old[..])
        );
    }

    /// `pa-24`: o jogo parado no meio da gravação deixa o arquivo vazio ou cortado. O fim do teste
    /// não o guarda por cima da cópia boa, e o teste seguinte a devolve.
    #[test]
    fn arquivo_cortado_no_fim_do_jogo_nao_vira_a_copia() {
        const GOOD: &str = "version:3955\nlang:pt_br\nkey_key.jump:key.keyboard.j\n";
        let dir = temp_dir();
        let (personal, dirs) = played(dir.path(), GOOD);
        for cut in ["", "version:3955\nlang:pt"] {
            fs::write(dirs.game_dir.join("options.txt"), cut).unwrap();
            assert!(personal.save_from(&dirs).unwrap().is_empty(), "{cut:?}");
            assert_eq!(kept(&personal), GOOD, "{cut:?}");

            let report = personal.sync(&dirs).unwrap();
            assert_eq!(report.restored, ["options.txt"], "{cut:?}");
            assert_eq!(in_test(&dirs), GOOD, "{cut:?}");
            assert_eq!(kept(&personal), GOOD, "{cut:?}");
        }
        // As teclas mudadas no teste seguinte continuam sendo guardadas.
        let newer = GOOD.replace("keyboard.j", "keyboard.k");
        fs::write(dirs.game_dir.join("options.txt"), &newer).unwrap();
        assert_eq!(personal.save_from(&dirs).unwrap(), ["options.txt"]);
        assert_eq!(kept(&personal), newer);
    }

    /// Um arquivo recusado não impede os outros de serem guardados no mesmo fim de teste.
    #[test]
    fn arquivo_recusado_no_fim_do_jogo_nao_segura_os_outros() {
        let dir = temp_dir();
        let (personal, dirs) = played(dir.path(), "lang:pt_br\n");
        let map = dirs.game_dir.join("config/xaerominimap.txt");
        fs::create_dir_all(dirs.game_dir.join("config")).unwrap();
        fs::write(&map, "zoom:2\n").unwrap();
        save(&personal, &dirs);

        fs::write(&map, "").unwrap();
        fs::write(dirs.game_dir.join("options.txt"), "lang:en_us\n").unwrap();
        assert_eq!(personal.save_from(&dirs).unwrap(), ["options.txt"]);
        assert_eq!(kept(&personal), "lang:en_us\n");
        sync(&personal, &dirs);
        assert_eq!(fs::read_to_string(&map).unwrap(), "zoom:2\n");
    }

    /// Sem cópia guardada não há o que proteger: o fim do teste guarda o que o jogo deixou.
    #[test]
    fn sem_copia_o_fim_do_jogo_guarda_o_que_houver() {
        let dir = temp_dir();
        let (personal, dirs) = played(dir.path(), "version:3955\nlang:pt");
        assert_eq!(kept(&personal), "version:3955\nlang:pt");
        // O arquivo inteiro do teste seguinte toma o lugar dele.
        fs::write(dirs.game_dir.join("options.txt"), "lang:pt_br\n").unwrap();
        save(&personal, &dirs);
        assert_eq!(kept(&personal), "lang:pt_br\n");
    }

    /// `pb-24`: outra instância mudou a cópia e o jogo mudou esta depois do registro. Vence a da
    /// instância, e a cópia que perdeu fica guardada à parte.
    #[test]
    fn copia_que_perde_para_a_instancia_fica_guardada_a_parte() {
        let dir = temp_dir();
        let (personal, dirs) = played(dir.path(), "lang:pt_br\n");
        let previous = dir.path().join("personal/previous/options.txt");
        let lost = || fs::read_to_string(&previous).ok();
        // Só a instância mudou: a cópia é a mesma do último teste, e nada se perde.
        fs::write(dirs.game_dir.join("options.txt"), "lang:es_es\n").unwrap();
        sync(&personal, &dirs);
        assert_eq!(lost(), None);
        // Só a cópia mudou: é ela que volta.
        personal.store("options.txt", b"lang:it_it\n").unwrap();
        sync(&personal, &dirs);
        assert_eq!(lost(), None);

        personal.store("options.txt", b"lang:en_us\n").unwrap();
        fs::write(dirs.game_dir.join("options.txt"), "lang:fr_fr\n").unwrap();
        let report = personal.sync(&dirs).unwrap();
        assert_eq!(report.saved, ["options.txt"]);
        assert_eq!(in_test(&dirs), "lang:fr_fr\n");
        assert_eq!(kept(&personal), "lang:fr_fr\n");
        assert_eq!(lost().as_deref(), Some("lang:en_us\n"));

        // O teste seguinte não mexe nela, e ela não vira uma config pessoal.
        assert_eq!(personal.sync(&dirs).unwrap(), PersonalSync::default());
        assert_eq!(lost().as_deref(), Some("lang:en_us\n"));
        assert!(
            !personal
                .paths()
                .iter()
                .any(|path| path.contains("previous"))
        );
    }
}
