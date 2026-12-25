//! A tabela da regra, um arquivo por assunto. Dentro de cada arquivo, as linhas ficam na ordem
//! alfabética do nome. As fases de uma operação podem estar em mais de um arquivo.

mod add_mods;
mod ai_reads;
mod already_compliant;
mod change_version;
mod exports;
mod graph;
mod initial_mods_and_link;
mod list_and_details;
mod no_network;
mod publish;
mod server_pack;
mod test_session;
mod updates;

use super::Row;

/// Os arquivos da tabela.
pub(super) const FILES: &[(&str, &[Row])] = &[
    ("add_mods", add_mods::ROWS),
    ("ai_reads", ai_reads::ROWS),
    ("already_compliant", already_compliant::ROWS),
    ("change_version", change_version::ROWS),
    ("exports", exports::ROWS),
    ("graph", graph::ROWS),
    ("initial_mods_and_link", initial_mods_and_link::ROWS),
    ("list_and_details", list_and_details::ROWS),
    ("no_network", no_network::ROWS),
    ("publish", publish::ROWS),
    ("server_pack", server_pack::ROWS),
    ("test_session", test_session::ROWS),
    ("updates", updates::ROWS),
];

/// Os pacotes que ainda têm pendências a resolver.
pub(super) const PACKAGES: &[&str] = &[
    "adicionar-mods",
    "atualizacoes",
    "casos-do-que-ja-cumpre",
    "conferir-comandos-sem-rede",
    "exportacoes-e-prism",
    "leituras-da-ia",
    "lista-e-detalhes",
    "mods-iniciais-e-link",
    "pacote-de-servidor",
    "publicacao",
    "testar-sem-segurar-o-pack",
    "trocar-versao-e-ia",
];
