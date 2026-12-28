//! Os comandos sem rede ou sem trava, e as propostas que não usam rede.

use crate::lock_rule_tests::{Proof, Row, Rule, case};

const ANNOTATION_WRITE: Rule = Rule::NoNetwork {
    reason: "edição local do arquivo de notas e grupos",
    proof: Proof::Reading(
        "commands/annotations.rs, write: sob write_for, só pack_root e annotations::apply (inventário local e commit_without_refresh)",
    ),
};

pub(super) const ROWS: &[Row] = &[
    (
        "add_link_download",
        Rule::NoLock(
            "baixa para a pasta temporária do Warden; do pack, só confere que a pasta existe",
        ),
    ),
    (
        "add_link_modrinth",
        Rule::NoLock("consulta o link no Modrinth; do pack, só confere que a pasta existe"),
    ),
    (
        "add_local_apply",
        Rule::NoNetwork {
            reason: "grava pela PackTransaction, com o packwiz refresh, que não usa a rede",
            proof: Proof::Reading(
                "commands/add_local.rs, add_local_apply: sob a escrita, só warden_project::add::add_local_apply, que lê o pack e os arquivos escolhidos e grava; a procura pelo hash nas lojas é de add_local_inspect",
            ),
        },
    ),
    (
        "add_local_choose_files",
        Rule::NoLock("abre o diálogo de arquivos; do pack, só confere que a pasta existe"),
    ),
    (
        "add_local_discard",
        Rule::NoLock("esquece os arquivos escolhidos, guardados na memória"),
    ),
    (
        "ai_log_choose",
        Rule::NoLock("abre o diálogo de arquivos e guarda o caminho na memória"),
    ),
    (
        "ai_models_get",
        Rule::NoLock("consulta o provedor da IA; não recebe pack"),
    ),
    (
        "ai_models_of",
        Rule::NoLock("consulta o provedor da IA; não recebe pack"),
    ),
    (
        "ai_order_set",
        Rule::NoLock("grava os ajustes da IA; não recebe pack"),
    ),
    (
        "ai_proposal_discard",
        Rule::NoLock("muda só a conversa, nos dados do Warden"),
    ),
    (
        "ai_provider_set",
        Rule::NoLock("grava os ajustes da IA; não recebe pack"),
    ),
    (
        "ai_settings_get",
        Rule::NoLock("lê os ajustes da IA e o cofre do sistema; não recebe pack"),
    ),
    (
        "ai_sources_list",
        Rule::NoLock("lê só as sessões de teste, nos dados do Warden"),
    ),
    ("ai_standalone_delete", Rule::NoLock("conversa sem pack")),
    ("ai_standalone_get", Rule::NoLock("conversa sem pack")),
    ("ai_standalone_list", Rule::NoLock("conversas sem pack")),
    (
        "ai_standalone_log_choose",
        Rule::NoLock("abre o diálogo de arquivos; conversa sem pack"),
    ),
    (
        "ai_standalone_preview",
        Rule::NoLock("usa a rede numa conversa sem pack"),
    ),
    (
        "ai_standalone_run",
        Rule::NoLock(
            "usa a rede numa conversa sem pack: das ferramentas, só o log e a busca de issues",
        ),
    ),
    ("ai_standalone_send", Rule::NoLock("conversa sem pack")),
    ("ai_standalone_start", Rule::NoLock("conversa sem pack")),
    ("annotation_set_note", ANNOTATION_WRITE),
    (
        "annotations_get",
        Rule::NoNetwork {
            reason: "só arquivos do pack",
            proof: Proof::Reading(
                "commands/annotations.rs, annotations_get: sob read, só pack_root, read_inventory e annotations::read",
            ),
        },
    ),
    ("app_info", Rule::NoLock("só constantes do programa")),
    (
        "bisect_answer",
        Rule::NoLock("entrega a resposta à busca que está rodando, pela memória"),
    ),
    (
        "bisect_cancel",
        Rule::NoLock(
            "sinaliza a busca que está rodando ou grava o estado dela, nos dados do Warden",
        ),
    ),
    (
        "bisect_get",
        Rule::NoLock("lê o estado da busca, nos dados do Warden"),
    ),
    (
        "bisect_pause",
        Rule::NoLock("sinaliza a busca que está rodando, pela memória"),
    ),
    (
        "bisect_round_log",
        Rule::NoLock("lê os logs da rodada, nos dados do Warden"),
    ),
    (
        "capture_apply",
        Rule::NoNetwork {
            reason: "grava pela PackTransaction, com o packwiz refresh, que não usa a rede",
            proof: Proof::Case(case!(no_network::apply_capture)),
        },
    ),
    (
        "capture_discard",
        Rule::NoNetwork {
            reason: "só disco, na instância",
            proof: Proof::Case(case!(no_network::discard_capture)),
        },
    ),
    (
        "capture_get",
        Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(
                "commands/capture.rs, capture_get: warden_instance::capture_view lê a captura, a linha de base e os arquivos do pack",
            ),
        },
    ),
    (
        "capture_texts",
        Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(
                "commands/capture.rs, capture_texts: warden_instance::capture_texts lê a captura, a linha de base e um arquivo do pack",
            ),
        },
    ),
    (
        "catalog_loader_versions",
        Rule::NoLock("consulta o catálogo; não recebe pack"),
    ),
    (
        "catalog_minecraft_versions",
        Rule::NoLock("consulta o catálogo; não recebe pack"),
    ),
    (
        "cf_blocked_list",
        Rule::NoLock("lê a lista de downloads manuais, na memória"),
    ),
    (
        "cf_blocked_open_page",
        Rule::NoLock("só abre o endereço no navegador"),
    ),
    (
        "cf_blocked_provide_file",
        Rule::NoLock("abre o diálogo de arquivos e copia o escolhido para o cache"),
    ),
    (
        "config_bring",
        Rule::NoNetwork {
            reason: "grava pela PackTransaction, com o packwiz refresh, que não usa a rede",
            proof: Proof::Reading(
                "commands/configs_places.rs, config_bring: PersonalConfigs::load, bring_bytes (lê os dois arquivos) e PackTransaction::commit",
            ),
        },
    ),
    (
        "config_bring_many",
        Rule::NoNetwork {
            reason: "grava pela PackTransaction, com o packwiz refresh, que não usa a rede",
            proof: Proof::Case(case!(no_network::bring_and_take_out_configs)),
        },
    ),
    (
        "config_compare",
        Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(
                "commands/configs_places.rs, config_compare: warden_project::config_places::compare_places lê os dois arquivos",
            ),
        },
    ),
    (
        "config_copy_to_defaultconfigs",
        Rule::NoNetwork {
            reason: "grava pela PackTransaction, com o packwiz refresh, que não usa a rede",
            proof: Proof::Case(case!(no_network::copy_to_defaultconfigs)),
        },
    ),
    (
        "config_form",
        Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(
                "commands/configs_form.rs, config_form: a guarda cobre só jar_files, que lista os jars; os rótulos são lidos depois, sem ela",
            ),
        },
    ),
    (
        "config_form_apply",
        Rule::NoLock("só transforma o texto recebido; não recebe pack"),
    ),
    (
        "config_keep_personal_out",
        Rule::NoNetwork {
            reason: "grava pela PackTransaction, com o packwiz refresh, que não usa a rede",
            proof: Proof::Reading(
                "commands/configs_places.rs, config_keep_personal_out: PersonalConfigs::load e take_out_of_pack, que copia o arquivo e chama PackTransaction::commit",
            ),
        },
    ),
    (
        "config_kept_in_versions",
        Rule::NoNetwork {
            reason: "só disco: o pack e o repositório git dele",
            proof: Proof::Case(case!(no_network::bring_and_take_out_configs)),
        },
    ),
    (
        "config_mark_personal",
        Rule::NoNetwork {
            reason: "grava pela PackTransaction, com o packwiz refresh, que não usa a rede",
            proof: Proof::Reading(
                "commands/configs_places.rs, config_mark_personal: check_can_be_personal, PersonalConfigs::mark e take_out_of_pack, que copia o arquivo e chama PackTransaction::commit",
            ),
        },
    ),
    (
        "config_overview",
        Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(
                "commands/configs_places.rs, config_overview: PersonalConfigs::load e warden_project::config_places::overview, que lista e compara as duas pastas",
            ),
        },
    ),
    (
        "config_personal_in_pack",
        Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(
                "commands/configs_places.rs, config_personal_in_pack: PersonalConfigs::load e warden_project::config_places::personal_in_pack, que procura cada caminho nas pastas do pack",
            ),
        },
    ),
    (
        "config_preserve",
        Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(
                "commands/configs_form.rs, config_preserve: warden_project::preserve::preserve_of lê a config e o índice",
            ),
        },
    ),
    (
        "config_read",
        Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(
                "commands/configs.rs, config_read: warden_project::configs::read_file",
            ),
        },
    ),
    (
        "config_restore_default",
        Rule::NoLock("só transforma o texto recebido; não recebe pack"),
    ),
    (
        "config_revert",
        Rule::NoNetwork {
            reason: "só disco, na instância",
            proof: Proof::Reading(
                "commands/configs_places.rs, config_revert: revert_bytes lê os dois arquivos e atomic_write grava na instância",
            ),
        },
    ),
    (
        "config_search",
        Rule::NoLock("usa o índice da busca, que lê as configs sem a trava (ADR-0078, item 6)"),
    ),
    (
        "config_set_preserve",
        Rule::NoNetwork {
            reason: "grava pela PackTransaction, com o packwiz refresh, que não usa a rede",
            proof: Proof::Case(case!(no_network::set_preserve)),
        },
    ),
    (
        "config_take_out",
        Rule::NoNetwork {
            reason: "grava na instância e pela PackTransaction, com o packwiz refresh, que não usa a rede",
            proof: Proof::Case(case!(no_network::bring_and_take_out_configs)),
        },
    ),
    (
        "config_tree",
        Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(
                "commands/configs.rs, config_tree: warden_project::configs::list_files",
            ),
        },
    ),
    (
        "config_unmark_personal",
        Rule::NoNetwork {
            reason: "disco e, no que só a lista do pack mostra, a PackTransaction com o packwiz refresh, que não usa a rede",
            proof: Proof::Reading(
                "commands/configs_places.rs, config_unmark_personal: PersonalConfigs::load e unmark; antes, atomic_write da cópia única na instância ou give_back_to_pack, que chama PersonalConfigs::sync e PackTransaction::commit",
            ),
        },
    ),
    (
        "config_write",
        Rule::NoNetwork {
            reason: "grava pela PackTransaction, com o packwiz refresh, que não usa a rede",
            proof: Proof::Case(case!(no_network::write_config)),
        },
    ),
    (
        "console_grouped",
        Rule::NoNetwork {
            reason: "lê o pack com a trava e a solta antes de ler o log",
            proof: Proof::Reading(
                "commands/console.rs, grouped, e commands/diagnostics/input.rs, read_snapshot: a guarda acaba nela, e warden_project::inventory::inventory recebe None no lugar do cliente do Modrinth",
            ),
        },
    ),
    (
        "console_grouped_lines",
        Rule::NoNetwork {
            reason: "lê o pack com a trava e a solta antes de ler o log",
            proof: Proof::Reading(
                "commands/console.rs, grouped, e commands/diagnostics/input.rs, read_snapshot: a guarda acaba nela, e warden_project::inventory::inventory recebe None no lugar do cliente do Modrinth",
            ),
        },
    ),
    (
        "crash_get",
        Rule::NoLock("lê só as sessões de teste, nos dados do Warden"),
    ),
    (
        "crashes_list",
        Rule::NoLock("lê só as sessões de teste, nos dados do Warden"),
    ),
    (
        "crashes_prune",
        Rule::NoLock("apaga só sessões de teste, nos dados do Warden"),
    ),
    (
        "curseforge_icons",
        Rule::NoLock("consulta os projetos na CurseForge pelos IDs; não recebe pack"),
    ),
    (
        "diagnostics_crash_get",
        Rule::NoNetwork {
            reason: "lê o pack com a trava e a solta antes da análise, que é só disco; o resultado gravado que cita a Fabric API original lê o pack do mesmo jeito",
            proof: Proof::Case(case!(no_network::diagnose_crash)),
        },
    ),
    (
        "diagnostics_dependency_find",
        Rule::NoLock("consulta a loja; do pack, só confere que a pasta existe"),
    ),
    (
        "diagnostics_ignore",
        Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(
                "commands/diagnostics/mod.rs, diagnostics_ignore: a guarda cobre só write_ignored (report.rs), que grava .warden/project.toml",
            ),
        },
    ),
    (
        "diagnostics_redact",
        Rule::NoLock("só redige o texto recebido; do pack, só confere que a pasta existe"),
    ),
    (
        "diagnostics_report_get",
        Rule::NoLock("lê o relatório guardado e o pack sem a trava (ADR-0078, item 6)"),
    ),
    (
        "discover_categories",
        Rule::NoLock("lista fixa de categorias; não recebe pack"),
    ),
    (
        "export_exclude",
        Rule::NoNetwork {
            reason: "grava pela PackTransaction, com o packwiz refresh, que não usa a rede",
            proof: Proof::Reading(
                "commands/export.rs, export_exclude: warden_export::exclude_from_pack lê o índice e grava o .packwizignore com PackTransaction::commit",
            ),
        },
    ),
    (
        "export_preview",
        Rule::NoNetwork {
            reason: "disco e git local",
            proof: Proof::Reading(
                "commands/export.rs, export_preview: warden_export::preview lê os arquivos do índice, a higiene e as mudanças desde a última versão",
            ),
        },
    ),
    (
        "export_reveal",
        Rule::NoLock("só mostra o arquivo na pasta; não recebe pack"),
    ),
    (
        "github_status",
        Rule::NoNetwork {
            reason: "git local, packs.json e o cofre do sistema; não consulta o GitHub",
            proof: Proof::Case(case!(no_network::github_status)),
        },
    ),
    ("groups_create", ANNOTATION_WRITE),
    ("groups_delete", ANNOTATION_WRITE),
    ("groups_rename", ANNOTATION_WRITE),
    (
        "health_get",
        Rule::NoLock("lê o pack sem a trava (ADR-0078, item 6) e grava a nota em packs.json"),
    ),
    ("health_list", Rule::NoLock("lê só packs.json, na memória")),
    (
        "import_analyze",
        Rule::NoLock("lê o arquivo escolhido e consulta as lojas; ainda não há pack"),
    ),
    (
        "import_apply",
        Rule::NoLock("cria um pack novo: ninguém mais o conhece até o registro, no fim"),
    ),
    (
        "import_choose_file",
        Rule::NoLock("só abre o diálogo de arquivos"),
    ),
    (
        "import_detect",
        Rule::NoLock("lê o arquivo escolhido; ainda não há pack"),
    ),
    (
        "import_discard",
        Rule::NoLock("esquece a importação, guardada na memória"),
    ),
    (
        "import_review",
        Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(
                "commands/import.rs, review_impl: warden_import::pending_review lê .warden/project.toml",
            ),
        },
    ),
    (
        "import_review_done",
        Rule::NoNetwork {
            reason: "só packs.json",
            proof: Proof::Reading(
                "commands/import.rs, import_review_done: sob a escrita, só Registry::set_extra",
            ),
        },
    ),
    (
        "initial_mods_offer",
        Rule::NoLock("consulta as lojas antes de criar o pack"),
    ),
    (
        "instance_optional_choices_get",
        Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(
                "commands/item_options.rs, instance_optional_choices_get: optional_items só chama scan (inventory.rs); OptionalChoices::load lê o arquivo das escolhas da instância",
            ),
        },
    ),
    (
        "instance_recreate",
        Rule::NoNetwork {
            reason: "só disco: apaga arquivos da instância",
            proof: Proof::Case(case!(no_network::recreate_instance)),
        },
    ),
    (
        "instance_reveal_folder",
        Rule::NoLock("só abre a pasta da instância"),
    ),
    (
        "instance_set_optional_choices",
        Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(
                "commands/item_options.rs, instance_set_optional_choices: optional_items só chama scan (inventory.rs); OptionalChoices::save grava o arquivo das escolhas da instância",
            ),
        },
    ),
    (
        "instance_worlds_list",
        Rule::NoLock("lista os mundos da instância"),
    ),
    (
        "inventory_include_outside",
        Rule::NoNetwork {
            reason: "grava pela PackTransaction, com o packwiz refresh, que não usa a rede",
            proof: Proof::Reading(
                "commands/inventory.rs, inventory_include_outside: sob a escrita, só PackTransaction::commit, sem mudanças",
            ),
        },
    ),
    (
        "item_open_file",
        Rule::NoLock("só confere que o arquivo existe e o abre no programa padrão"),
    ),
    (
        "item_option_get",
        Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(
                "commands/item_options.rs, item_option_get: warden_project::optional::option_of só chama scan (inventory.rs), que lê o índice e os metafiles",
            ),
        },
    ),
    (
        "item_set_optional",
        Rule::NoNetwork {
            reason: "grava pela PackTransaction, com o packwiz refresh, que não usa a rede",
            proof: Proof::Case(case!(no_network::set_optional)),
        },
    ),
    (
        "items_remove",
        Rule::NoNetwork {
            reason: "git, packwiz refresh (sem rede) e a Lixeira do sistema",
            proof: Proof::Case(case!(no_network::remove_items)),
        },
    ),
    ("items_set_groups", ANNOTATION_WRITE),
    (
        "items_set_pinned",
        Rule::NoNetwork {
            reason: "grava pela PackTransaction, com o packwiz refresh, que não usa a rede",
            proof: Proof::Case(case!(no_network::set_pinned)),
        },
    ),
    (
        "items_set_side",
        Rule::NoNetwork {
            reason: "grava pela PackTransaction, com o packwiz refresh, que não usa a rede",
            proof: Proof::Case(case!(no_network::set_side)),
        },
    ),
    (
        "java_choice",
        Rule::NoLock("só os Javas do computador; não recebe pack"),
    ),
    (
        "java_runtime_remove",
        Rule::NoLock("Javas do Warden; lê os packs sem a trava (ADR-0078, item 6)"),
    ),
    (
        "java_runtimes_check_updates",
        Rule::NoLock("consulta as fontes de Java; não recebe pack"),
    ),
    (
        "java_runtimes_list",
        Rule::NoLock("Javas do Warden; lê os packs sem a trava (ADR-0078, item 6)"),
    ),
    (
        "java_runtimes_remove_unused",
        Rule::NoLock("Javas do Warden; lê os packs sem a trava (ADR-0078, item 6)"),
    ),
    (
        "kits_list",
        Rule::NoLock("lista fixa de kits; não recebe pack"),
    ),
    (
        "logs_reveal_folder",
        Rule::NoLock("só abre a pasta dos registros; não recebe pack"),
    ),
    (
        "operation_cancel",
        Rule::NoLock("sinaliza uma tarefa, na memória"),
    ),
    ("operations_list", Rule::NoLock("lê as tarefas, na memória")),
    (
        "pack_choose_folder",
        Rule::NoLock("só abre o diálogo de pasta"),
    ),
    (
        "pack_create",
        Rule::NoLock(
            "usa a rede e cria um pack novo: ninguém mais o conhece até o registro, no fim",
        ),
    ),
    (
        "pack_create_check",
        Rule::NoLock("só confere o nome e a pasta de destino; ainda não há pack"),
    ),
    (
        "pack_create_defaults",
        Rule::NoLock("lê os ajustes do Warden; não recebe pack"),
    ),
    ("pack_forget", Rule::NoLock("muda só packs.json")),
    (
        "pack_get",
        Rule::NoLock("lê a linha do pack sem a trava (ADR-0078, item 6)"),
    ),
    (
        "pack_hygiene_fix",
        Rule::NoNetwork {
            reason: "git, packwiz refresh (sem rede) e a Lixeira do sistema",
            proof: Proof::Reading(
                "commands/packs.rs, pack_hygiene_fix: read_pack e warden_project::hygiene::fix, que cria o ponto de segurança, chama PackTransaction::commit e manda para a Lixeira",
            ),
        },
    ),
    (
        "pack_hygiene_scan",
        Rule::NoLock("lê o pack sem a trava (ADR-0078, item 6); a limpeza confere de novo com ela"),
    ),
    (
        "pack_import",
        Rule::NoLock("abre uma pasta ainda não registrada, sem rede (ADR-0078, item 6)"),
    ),
    (
        "pack_import_preview",
        Rule::NoLock("lê uma pasta ainda não registrada (ADR-0078, item 6)"),
    ),
    (
        "pack_meta_get",
        Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(
                "commands/pack_meta.rs, pack_meta_get: warden_project::meta::read_meta",
            ),
        },
    ),
    (
        "pack_relocate",
        Rule::NoLock(
            "confere a pasta nova, ainda não registrada, grava nela o identificador que faltar e \
             muda packs.json (ADR-0078, item 6)",
        ),
    ),
    (
        "pack_reveal_folder",
        Rule::NoLock("só mostra a pasta do pack"),
    ),
    (
        "pack_test_settings_get",
        Rule::NoLock("lê packs.json e se a instância existe"),
    ),
    (
        "pack_update_meta",
        Rule::NoNetwork {
            reason: "só disco: pack.toml e packs.json",
            proof: Proof::Case(case!(no_network::update_meta)),
        },
    ),
    (
        "pack_watch_start",
        Rule::NoNetwork {
            reason: "liga o vigia; só pede a trava para devolver o nome de uma pasta que uma volta interrompida deixou",
            proof: Proof::Case(case!(no_network::recover_folder_names)),
        },
    ),
    (
        "pack_watch_stop",
        Rule::NoLock("desliga o vigia, na memória"),
    ),
    (
        "packs_list",
        Rule::NoLock("lê os packs sem a trava (ADR-0078, item 6)"),
    ),
    (
        "packs_list_recovery",
        Rule::NoLock("lê, na memória, o que houve com packs.json ao abrir; não recebe pack"),
    ),
    (
        "perf_last_test",
        Rule::NoLock("lê só as sessões de teste, nos dados do Warden"),
    ),
    (
        "perf_open_spark_viewer",
        Rule::NoLock("lê a sessão de teste e abre o navegador"),
    ),
    (
        "perf_report_get",
        Rule::NoLock("lê só a sessão de teste, nos dados do Warden"),
    ),
    (
        "prism_reveal",
        Rule::NoLock("só mostra o arquivo na pasta; não recebe pack"),
    ),
    (
        "problem_report_capture",
        Rule::NoLock("copia a imagem da janela; não recebe pack"),
    ),
    (
        "project_details",
        Rule::NoLock("consulta a loja; do pack, só confere que a pasta existe"),
    ),
    (
        "project_gallery",
        Rule::NoLock("consulta a loja; do pack, só confere que a pasta existe"),
    ),
    (
        "proposal:edit_config",
        Rule::NoNetwork {
            reason: "lê a config com a trava e a grava como o editor de configs",
            proof: Proof::Case(case!(no_network::edit_config_proposal)),
        },
    ),
    (
        "proposal:run_test",
        Rule::NoLock("só pede à interface que abra o teste"),
    ),
    (
        "proposal:start_bisect",
        Rule::NoLock("só pede à interface que abra a busca"),
    ),
    (
        "proposal:test_settings",
        Rule::NoLock("lê e grava só o perfil do teste, nos dados do Warden"),
    ),
    ("quit_force", Rule::NoLock("só sai do Warden")),
    (
        "quit_hold",
        Rule::NoLock("só encerra a espera do fechamento, na memória"),
    ),
    (
        "safety_point_recover",
        Rule::NoNetwork {
            reason: "git local e packs.json",
            proof: Proof::Case(case!(no_network::recover_safety_point)),
        },
    ),
    (
        "safety_points_list",
        Rule::NoNetwork {
            reason: "git local",
            proof: Proof::Reading(
                "commands/versioning.rs, safety_points_list: PackRepo::safety_points lê as referências do repositório do pack",
            ),
        },
    ),
    (
        "scripts_copy_to_instance",
        Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(
                "commands/scripts.rs, scripts_copy_to_instance: warden_scripts::copy_to_instance copia um arquivo do pack para a instância e para a pasta do servidor local aberto",
            ),
        },
    ),
    (
        "scripts_info",
        Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(
                "commands/scripts.rs, scripts_info: read_env lê o pack e os jars já baixados (DownloadCache::find, que só olha o cache)",
            ),
        },
    ),
    (
        "scripts_open_vscode",
        Rule::NoLock("só abre a pasta da instância no VS Code"),
    ),
    (
        "scripts_problems",
        Rule::NoLock("lê o pack sem a trava (ADR-0078, item 6) e consulta o KubeJS do jogo aberto"),
    ),
    (
        "scripts_reload",
        Rule::NoLock(
            "lê o pack sem a trava (ADR-0078, item 6), chama o KubeJS do jogo aberto e, com o servidor local, leva a ele os scripts da instância",
        ),
    ),
    (
        "scripts_reload_route",
        Rule::NoLock("lê o pack sem a trava (ADR-0078, item 6)"),
    ),
    (
        "secrets_migration_retry",
        Rule::NoLock("só o cofre do sistema e os ajustes; não recebe pack"),
    ),
    (
        "secrets_overview",
        Rule::NoLock("só o cofre do sistema; não recebe pack"),
    ),
    (
        "secrets_remove",
        Rule::NoLock("só o cofre do sistema; não recebe pack"),
    ),
    (
        "secrets_set",
        Rule::NoLock("só o cofre do sistema; não recebe pack"),
    ),
    (
        "secrets_status",
        Rule::NoLock("só o cofre do sistema; não recebe pack"),
    ),
    (
        "secrets_test",
        Rule::NoLock("testa a chave pela internet; não recebe pack"),
    ),
    (
        "server_current",
        Rule::NoLock("lê o servidor aberto, na memória"),
    ),
    (
        "server_eula_accept",
        Rule::NoLock("grava os ajustes do Warden; não recebe pack"),
    ),
    (
        "server_eula_revoke",
        Rule::NoLock("grava os ajustes do Warden; não recebe pack"),
    ),
    (
        "server_pack_reveal",
        Rule::NoLock("só mostra o arquivo na pasta; não recebe pack"),
    ),
    (
        "server_plan",
        Rule::NoLock("lê o pack sem a trava (ADR-0078, item 6)"),
    ),
    (
        "server_send_command",
        Rule::NoLock("escreve no console do servidor aberto"),
    ),
    (
        "server_session_log",
        Rule::NoLock("lê só a sessão de teste, nos dados do Warden"),
    ),
    (
        "settings_choose_packs_dir",
        Rule::NoLock("abre o diálogo de pasta e grava os ajustes; não recebe pack"),
    ),
    (
        "settings_get",
        Rule::NoLock("lê os ajustes do Warden; não recebe pack"),
    ),
    (
        "settings_status",
        Rule::NoLock("lê os ajustes do Warden; não recebe pack"),
    ),
    (
        "settings_update",
        Rule::NoLock("grava os ajustes do Warden; não recebe pack"),
    ),
    (
        "storage_clear_cache",
        Rule::NoLock("apaga o cache do Warden; dos packs, só usa os caminhos"),
    ),
    (
        "storage_usage",
        Rule::NoLock("mede as pastas do Warden; não recebe pack"),
    ),
    (
        "test_artifact_open",
        Rule::NoLock("lê a sessão de teste e abre o arquivo no programa padrão"),
    ),
    (
        "test_game_state",
        Rule::NoLock("lê o jogo aberto, na memória"),
    ),
    (
        "test_live_console",
        Rule::NoLock("lê o console do jogo aberto, na memória"),
    ),
    (
        "test_player_report",
        Rule::NoLock("lê só a sessão de teste, nos dados do Warden"),
    ),
    (
        "test_profile_create",
        Rule::NoLock("grava só os perfis do teste, em packs.json"),
    ),
    (
        "test_profile_delete",
        Rule::NoLock("grava só os perfis do teste, em packs.json"),
    ),
    (
        "test_profile_rename",
        Rule::NoLock("grava só os perfis do teste, em packs.json"),
    ),
    (
        "test_profile_select",
        Rule::NoLock("grava só os perfis do teste, em packs.json"),
    ),
    (
        "test_profiles_get",
        Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(
                "commands/profiles.rs, view: a guarda cobre só warden_project::meta::read_meta",
            ),
        },
    ),
    (
        "test_profiles_save",
        Rule::NoNetwork {
            reason: "só disco",
            proof: Proof::Reading(
                "commands/profiles.rs, view: a guarda cobre só warden_project::meta::read_meta; os perfis são gravados antes, sem ela",
            ),
        },
    ),
    (
        "test_quit_app",
        Rule::NoLock(
            "encerra o jogo e o servidor abertos, espera o teste terminar e só olha se alguém grava",
        ),
    ),
    (
        "test_session_get",
        Rule::NoLock("lê só a sessão de teste, nos dados do Warden"),
    ),
    (
        "test_session_save_log",
        Rule::NoLock("copia o log da sessão para onde a pessoa escolher"),
    ),
    (
        "test_sessions_list",
        Rule::NoLock("lê só as sessões de teste, nos dados do Warden"),
    ),
    (
        "test_stop",
        Rule::NoLock("encerra o jogo aberto ou cancela a preparação dele"),
    ),
    (
        "unsaved_discard",
        Rule::NoNetwork {
            reason: "git local e o packwiz refresh, que não usa a rede",
            proof: Proof::Case(case!(no_network::discard_unsaved)),
        },
    ),
    (
        "updates_report",
        Rule::NoLock("lê o último relatório, na memória"),
    ),
    (
        "version_notes",
        Rule::NoLock("consulta a loja; do pack, só confere que a pasta existe"),
    ),
    (
        "version_restore",
        Rule::NoNetwork {
            reason: "git local e packs.json",
            proof: Proof::Case(case!(no_network::restore_version)),
        },
    ),
    (
        "version_validate",
        Rule::NoNetwork {
            reason: "git local",
            proof: Proof::Reading(
                "commands/versioning.rs, version_validate: PackRepo::validate_new_version compara com as versões salvas",
            ),
        },
    ),
    (
        "window_set_maximize_area",
        Rule::NoLock("muda só a janela; não recebe pack"),
    ),
];
