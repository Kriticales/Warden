//! O pacote para servidor: casos do pacote `pacote-de-servidor`.

use std::sync::Arc;

use warden_export::{ServerPackOptions, ServerPackVariant};

use super::setup;
use crate::commands::inventory::pack_root;
use crate::commands::server_pack::{ServerPackRunRequest, run};
use crate::lock_rule_tests::support::packwiz;
use crate::lock_rule_tests::templates::{Failure, uses_network};
use crate::operations::OperationKind;

/// A lista de instaladores do Fabric, para o endereço do loader.
pub(crate) async fn server_pack_run_loader() -> Result<(), Failure> {
    let (dir, gate, state, pack) = setup(1).await;
    let destination = dir.path().join("servidor.zip");
    let command = {
        let state = Arc::clone(&state);
        async move {
            let root = pack_root(&state, pack).unwrap();
            let request = ServerPackRunRequest {
                options: ServerPackOptions {
                    variant: ServerPackVariant::Embedded,
                    memory_mb: 2048,
                    confirm_third_party: true,
                },
                validate: false,
            };
            let kind = OperationKind::new("export.serverPack");
            let operation = state.operations.start(kind, Some(pack), true);
            let cli = packwiz(&state);
            // Na pilha, o futuro da geração inteira passa do limite do `clippy::large_futures`.
            let result = Box::pin(run(
                &state,
                pack,
                &root,
                &destination,
                &request,
                &cli,
                &operation,
            ))
            .await;
            operation.finish(result)
        }
    };
    let installers = ("GET", "/catalog/v2/versions/installer");
    uses_network(&state.locks, &gate, pack, installers, command).await
}
