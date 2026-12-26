//! Eventos globais e o canal das operações longas (ARCHITECTURE §4.2 e §4.3).
//!
//! - Eventos globais (`app.emit`) são tipados com `tauri-specta` e registrados em
//!   `commands::builder`. Esta tarefa cria `operation-updated` e `pack-changed`; as tarefas donas
//!   de `game-state`, `server-state` e `ai-conversation-updated` acrescentam os seus aqui;
//!   a UI-01 acrescentou `title-bar-maximize`; a L-04, `game-state` e `game-quit-requested`; a
//!   P1-11, `local-files-dropped`.
//! - [`OperationEvent`] é o que passa pelo `Channel` de cada comando longo. As variantes
//!   `PerfSample`, `Round` e `ToolCall` da ARCHITECTURE §4.3 entram com as tarefas donas
//!   (L-08, D-10 e D-04; o `Round` veio com a D-12): este arquivo é registro acréscimo-apenas
//!   para eventos e variantes.

use serde::Serialize;
use tauri_specta::Event;
use warden_core::{OperationId, PackId, Progress};

use crate::error::AppError;
use crate::operations::{OperationKind, OperationSnapshot};
use crate::test_session::ConsoleLine;

/// `operation-updated`: uma operação mudou de estado, etapa ou progresso (painel Tarefas,
/// T22).
#[derive(Debug, Clone, Serialize, specta::Type, Event)]
#[serde(transparent)]
#[tauri_specta(event_name = "operation-updated")]
pub struct OperationUpdated(pub OperationSnapshot);

/// Parte do pack que mudou, para a interface invalidar só o necessário.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum PackArea {
    /// Mods, resource packs, shaders (lista do pack).
    Inventory,
    /// Configs.
    Configs,
    /// Informações do pack.
    Meta,
    /// Histórico de versões.
    History,
}

/// `pack-changed`: o pack mudou (escrita do Warden ou mudança externa, A-05).
#[derive(Debug, Clone, Serialize, specta::Type, Event)]
#[serde(rename_all = "camelCase")]
#[tauri_specta(event_name = "pack-changed")]
pub struct PackChanged {
    /// Pack alterado.
    pub pack_id: PackId,
    /// Partes alteradas.
    pub areas: Vec<PackArea>,
    /// A mudança veio de fora do Warden (editor, `git pull`): a interface avisa o usuário.
    pub external: bool,
}

/// `title-bar-maximize`: o mouse entrou, saiu ou apertou o botão maximizar da barra de título
/// própria (UI-01). Sobre esse botão quem recebe o mouse é uma janela nativa transparente
/// (`window_chrome`), para o Windows 11 mostrar o menu de encaixe; o evento devolve à interface
/// o estado que ela desenha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type, Event)]
#[serde(rename_all = "camelCase")]
#[tauri_specta(event_name = "title-bar-maximize")]
pub struct TitleBarMaximize {
    /// Mouse sobre o botão.
    pub hovered: bool,
    /// Botão do mouse apertado sobre o botão.
    pub pressed: bool,
}

/// `local-files-dropped`: arquivos soltos sobre a janela (P1-11; SPEC T06 e T08). Só os
/// `.jar`/`.zip` viram tokens; a interface nunca recebe os caminhos.
#[derive(Debug, Clone, Serialize, specta::Type, Event)]
#[serde(rename_all = "camelCase")]
#[tauri_specta(event_name = "local-files-dropped")]
pub struct LocalFilesDropped {
    /// Os arquivos aceitos.
    pub files: Vec<crate::commands::add_local::LocalFileRef>,
    /// Quantos ficaram de fora (pastas, outros tipos de arquivo).
    pub ignored: u32,
}

/// Situação do jogo de um pack (`game-state`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum GamePhase {
    /// Preparando o teste (Java, Minecraft, cópia do pack).
    Preparing,
    /// Jogo aberto.
    Running,
    /// Busca do culpado em andamento (D-12).
    Bisecting,
    /// O jogo fechou (último aviso da sessão).
    Exited,
}

/// `game-state`: o teste de um pack mudou de situação (cabeçalho do pack e "um jogo por vez";
/// L-04). Só existe um jogo por vez no Warden inteiro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type, Event)]
#[serde(rename_all = "camelCase")]
#[tauri_specta(event_name = "game-state")]
pub struct GameState {
    /// O pack testado.
    pub pack_id: PackId,
    /// Nome do pack ("Já existe um jogo em execução (pack X)").
    pub pack_name: String,
    /// Situação.
    pub state: GamePhase,
    /// A sessão gravada (nome da pasta), a partir da abertura do jogo.
    pub session_id: Option<String>,
    /// A operação do teste (painel Tarefas).
    pub operation_id: Option<OperationId>,
    /// Perfil do teste (`None` = o Padrão; os perfis são da L-08).
    pub profile: Option<String>,
    /// Início do teste (milissegundos desde 1970).
    #[specta(type = specta_typescript::Number)]
    pub started_at_ms: u64,
}

/// `game-quit-requested`: pediram para fechar o Warden com um jogo aberto. A interface
/// pergunta antes ("Fechar o Warden encerra o jogo"); confirmar chama `test_quit_app`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type, Event)]
#[serde(rename_all = "camelCase")]
#[tauri_specta(event_name = "game-quit-requested")]
pub struct GameQuitRequested {
    /// O jogo aberto.
    pub game: GameState,
}

/// Situação do fechamento que espera (`quit-waiting`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum QuitPhase {
    /// Parando as tarefas que podem ser canceladas (poucos segundos).
    Stopping,
    /// Esperando uma gravação terminar.
    Writing,
    /// A gravação demora: a interface pergunta se é para fechar mesmo assim. Repete enquanto
    /// ela não termina.
    Overdue,
    /// A espera acabou; a janela fecha em seguida.
    Done,
}

/// `quit-waiting`: pediram para fechar o Warden com uma gravação ou tarefa em curso. O Rust
/// espera e fecha sozinho; a interface só mostra a situação (`commands/quit.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type, Event)]
#[serde(rename_all = "camelCase")]
#[tauri_specta(event_name = "quit-waiting")]
pub struct QuitWaiting {
    /// Situação.
    pub phase: QuitPhase,
}

/// Origem de uma linha de log no canal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum LogSource {
    /// O jogo.
    Game,
    /// O servidor local (D4).
    Server,
    /// O sidecar do packwiz.
    Packwiz,
}

/// Uma linha do console (jogo, servidor ou packwiz).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    /// De onde veio.
    pub source: LogSource,
    /// Texto, sem códigos ANSI.
    pub text: String,
}

/// Evento do canal de uma operação longa (`Channel<OperationEvent>`).
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum OperationEvent {
    /// A operação começou.
    #[serde(rename_all = "camelCase")]
    Started {
        /// Identificador no registro de operações.
        operation_id: OperationId,
        /// Tipo da operação.
        kind: OperationKind,
    },
    /// Começou uma etapa.
    #[serde(rename_all = "camelCase")]
    Stage {
        /// Identificador estável da etapa.
        stage: String,
        /// Chave do texto da etapa no catálogo.
        label_key: String,
    },
    /// Andamento.
    Progress(Progress),
    /// Linhas de console (em lotes).
    Log {
        /// As linhas.
        lines: Vec<LogLine>,
    },
    /// Problema que não interrompe a operação.
    Warning {
        /// O problema.
        error: AppError,
    },
    /// Terminou; o resultado vem no retorno do comando.
    Finished,
    /// Linhas do console do teste (L-04), em lotes de até 50 ms.
    Console {
        /// As linhas, numeradas na sessão.
        lines: Vec<ConsoleLine>,
    },
    /// Amostra de desempenho do jogo, a cada 1 s e quando um tempo de carregamento muda
    /// (ARCHITECTURE §7.7; L-10, `test_hooks/perf.rs`).
    #[serde(rename_all = "camelCase")]
    PerfSample {
        /// RAM do processo e dos filhos, em MB (`None` antes da primeira medição).
        rss_mb: Option<u32>,
        /// Pico da RAM do processo até agora, em MB (`None` antes da primeira medição).
        peak_rss_mb: Option<u32>,
        /// Tempo até o jogo carregar, em ms desde a abertura do processo.
        loaded_ms: Option<u32>,
        /// Tempo até entrar no mundo, em ms.
        world_ms: Option<u32>,
        /// A última sessão de outra versão do pack, para "18 s a mais que na 1.4.2".
        previous: Option<warden_perf::PreviousLoad>,
        /// Memória do jogo usada (heap da JVM), em MB.
        heap_used_mb: Option<u32>,
        /// Memória máxima do jogo, em MB.
        heap_max_mb: Option<u32>,
        /// Coletas de memória até agora.
        gc_count: Option<u32>,
        /// Tempo parado em coletas, em ms.
        gc_ms: Option<u32>,
        /// O resto da memória do jogo (gráfico, "Pausas de coleta", o aviso de memória quase
        /// cheia), com leitura (L-11).
        heap: Option<warden_perf::HeapDetails>,
        /// Por que não há leitura da memória do jogo (`None`: há, ou ainda está procurando).
        heap_unavailable: Option<warden_perf::HeapUnavailable>,
    },
    /// Rodada da busca do culpado (ARCHITECTURE §9.7; D-12): começou (`result` vazio),
    /// terminou (com o veredito) ou, no modo assistido, está esperando a resposta.
    #[serde(rename_all = "camelCase")]
    Round {
        /// Número da rodada (a primeira é a 0).
        index: u32,
        /// Rodadas no total, no mínimo e no máximo (feitas + as que faltam).
        total_estimate: (u32, u32),
        /// Itens ligados nesta rodada.
        enabled: u32,
        /// Suspeitos agora.
        suspects: u32,
        /// O veredito, quando a rodada terminou.
        result: Option<warden_bisect::Verdict>,
        /// Modo assistido: esperando "Aconteceu", "Não aconteceu" ou "Não deu para testar".
        asking: bool,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eventos_do_canal_em_camel_case_com_tipo() {
        let operation: OperationId = "01J9ZQ0000000000000000000A".parse().unwrap();
        let events = [
            OperationEvent::Started {
                operation_id: operation,
                kind: OperationKind::new("pack.create"),
            },
            OperationEvent::Stage {
                stage: "download".into(),
                label_key: "test.stage.download".into(),
            },
            OperationEvent::Progress(Progress::bytes(5, Some(10))),
            OperationEvent::Log {
                lines: vec![LogLine {
                    source: LogSource::Game,
                    text: "[main/INFO]".into(),
                }],
            },
            OperationEvent::Finished,
        ];
        let json = serde_json::to_value(events).unwrap();
        assert_eq!(
            json,
            serde_json::json!([
                { "type": "started", "operationId": "01J9ZQ0000000000000000000A", "kind": "pack.create" },
                { "type": "stage", "stage": "download", "labelKey": "test.stage.download" },
                { "type": "progress", "current": 5, "total": 10, "unit": "bytes" },
                { "type": "log", "lines": [{ "source": "game", "text": "[main/INFO]" }] },
                { "type": "finished" },
            ])
        );
    }

    #[test]
    fn pack_changed_em_camel_case() {
        let pack: PackId = "01J9ZQ0000000000000000000A".parse().unwrap();
        let json = serde_json::to_value(PackChanged {
            pack_id: pack,
            areas: vec![PackArea::Inventory, PackArea::History],
            external: false,
        })
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "packId": "01J9ZQ0000000000000000000A", "areas": ["inventory", "history"], "external": false })
        );
    }
}
