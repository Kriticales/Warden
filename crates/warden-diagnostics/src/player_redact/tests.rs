use super::*;

const PERSONAL: &str = include_str!("../../tests/corpus-player/dados-pessoais.log");

fn learned(texts: &[&str]) -> Redactor {
    redactor(texts, RedactionProfile::new()).unwrap()
}

fn redacted(text: &str) -> String {
    redact(text, &learned(&[text])).unwrap()
}

/// CA-T30-04 (domínio): nada do que identifica alguém fica, e o que o diagnóstico usa fica.
#[test]
fn ca_t30_04_nenhum_dado_pessoal_fica_na_copia() {
    let safe = redacted(PERSONAL);
    for hidden in [
        "Maria",
        "Fulano",
        "Beltrana9",
        "Sicrano_X",
        "OutraPessoa",
        "UmaVisita",
        "Terceira_1",
        "Vale Sereno",
        "203.0.113.7",
        "eyJ",
        "0e5bd7d8",
    ] {
        assert!(!safe.contains(hidden), "{hidden} ficou:\n{safe}");
    }
    for kept in [
        "Minecraft Version: 1.20.1",
        "Zombie['Zombie'/400",
        "Setting user: <jogador>",
        r"Instances\<instância>\mods",
        "[Server thread/INFO]: <jogador> left the game",
        "at com.example.Mod.tick(Mod.java:10)",
        "create-1.20.1-6.0.8.jar                           |Create",
    ] {
        assert!(safe.contains(kept), "faltou {kept}:\n{safe}");
    }
    assert_eq!(safe.lines().count(), PERSONAL.lines().count());
    assert_eq!(
        redacted(&PERSONAL.replace('\n', "\r\n")),
        safe.replace('\n', "\r\n")
    );
    // A lista de mods sai igual da cópia redigida.
    assert_eq!(modlist::extract(&safe), modlist::extract(PERSONAL));
}

/// O nome que só um dos arquivos apresenta some também dos outros.
#[test]
fn ca_t30_04_nome_de_um_arquivo_some_dos_outros() {
    let log = "[10:00:00] [Render thread/INFO]: Setting user: Fulano_123\n";
    let crash = "\tEntity Name: Fulano_123\n\tNote: Aldeia do Sol\n";
    let launcher = "Instance name: Aldeia do Sol\n";
    let redactor = learned(&[log, crash, launcher]);
    assert_eq!(
        redact(crash, &redactor).unwrap(),
        "\tEntity Name: <jogador>\n\tNote: <instância>\n"
    );
}

#[test]
fn ca_t30_04_pastas_dos_launchers() {
    for (path, expected) in [
        (
            r"C:\Users\********\curseforge\minecraft\Instances\Céu Azul\mods\a.jar",
            r"C:\Users\********\curseforge\minecraft\Instances\<instância>\mods\a.jar",
        ),
        (
            "/home/********/.local/share/PrismLauncher/instances/Céu Azul/minecraft",
            "/home/********/.local/share/PrismLauncher/instances/<instância>/minecraft",
        ),
        (
            r"D:\\Jogos\\ModrinthApp\\profiles\\Céu Azul",
            r"D:\\Jogos\\ModrinthApp\\profiles\\<instância>",
        ),
        (
            "instances/Pack do Fulano's/config/x.toml",
            "instances/<instância>/config/x.toml",
        ),
        (
            "--gameDir D:\\Jogos\\Vale Sereno --assetsDir x",
            "--gameDir D:\\Jogos\\<instância> --assetsDir x",
        ),
        (
            "--gameDir \"D:\\Jogos\\Vale Sereno\\.minecraft\"",
            "--gameDir \"D:\\Jogos\\<instância>\\.minecraft\"",
        ),
        (
            "[--gameDir, /home/********/Instances/NeoForge 1.21.3, --assetsDir, /srv/assets]",
            "[--gameDir, /home/********/Instances/<instância>, --assetsDir, /srv/assets]",
        ),
        (
            "file:///D:/Jogos/instances/Vale%20Sereno/mods/a.jar em Vale Sereno",
            "file:///D:/Jogos/instances/<instância>/mods/a.jar em <instância>",
        ),
    ] {
        assert_eq!(redacted(path), expected);
        let crlf = format!("{path}\r\n");
        assert_eq!(redacted(&crlf), format!("{expected}\r\n"));
    }
}

/// Uma instância com nome de versão, de loader, de mod ou de palavra comum some do caminho, mas
/// não leva junto o que o diagnóstico e a identificação da versão leem.
#[test]
fn nome_comum_de_instancia_some_so_do_caminho() {
    for name in ["1.20.1", "Forge 1.20.1", "main", "Test", "Create"] {
        let text = format!(
            "[10:00:00] [main/INFO]: em C:\\Jogos\\Instances\\{name}\\mods\n\
             \tMinecraft Version: 1.20.1\n\tMod List: \n\
             \t\tcreate-1.20.1-6.0.8.jar |Create |create |6.0.8 |DONE |x\n\
             \tForge: net.minecraftforge:47.3.0\n\tlatest.log\n"
        );
        assert_eq!(
            redacted(&text),
            text.replace(&format!("Instances\\{name}\\"), "Instances\\<instância>\\")
        );
    }
}

/// Texto comum do log que parece nome não vira marcador.
#[test]
fn palavras_do_log_nao_viram_nomes() {
    let text = "[10:00:00] [main/INFO]: Loading players: 3\n\
                Players: 3 of 20\n\
                instance: com.example.Thing@1f\n\
                at dev.flywheel.instances.Bar\n\
                assets/flywheel/instances/cube.json\n\
                DeployerFakePlayer['Deployer'/12, l='x']\n\
                class_1642['Zumbi'/3, l='x']\n\
                [10:00:00] [main/INFO]: <init> falhou em 1.20.3\n\
                There are 0 of a max of 20 players online:\n\
                [10:00:01] [Server thread/INFO]: Stopping\n";
    assert_eq!(redacted(text), text);
}

#[test]
fn listas_antigas_e_nomes_do_fabric() {
    let safe = redacted(
        "[10:00:00] [Server thread/INFO]: There are 2/20 players online:\r\n\
         [10:00:00] [Server thread/INFO]: Alguem1, Outro_2\r\n\
         All players: [EntityPlayerMP['Antigo'/1, l='x'], class_3222['Novo_3'/2]]\r\n\
         GameProfile@1[id=<null>,name=Perfil4,properties={}]\r\n\
         [10:00:00] [Render thread/INFO]: [System] [CHAT] Visita_5 left the game\r\n\
         [10:00:00] [Server thread/INFO]: [Not Secure] <Fala_6> oi\r\n\
         Alguem1 Outro_2 Antigo Novo_3 Perfil4 Visita_5 Fala_6\r\n",
    );
    assert!(
        safe.ends_with(&format!("\n{}\r\n", ["<jogador>"; 7].join(" "))),
        "{safe}"
    );
}

/// A lição da revisão de 12/2026: com e sem os nomes novos, tudo o que a redação da D-02
/// escondia continua escondido, no texto inteiro e linha por linha.
#[test]
fn ca_t30_04_soma_a_redacao_do_diagnostico() {
    let secret = "valorprivado";
    for newline in ["\n", "\r\n"] {
        for pair in [
            ["token: Bearer", "password: valorprivado"],
            ["--accessToken", "valorprivado"],
            ["--username", "password: valorprivado"],
            ["hostname", "password: valorprivado"],
            ["--accessToken", "password: valorprivado"],
        ] {
            let text = [pair[0], pair[1], r"C:\Users\Maria\a", "203.0.113.7", ""].join(newline);
            let base = Redactor::new(RedactionProfile::new());
            let lines: Vec<String> = base
                .redact_lines(&text, |_| true)
                .into_iter()
                .map(|(_, line)| line + newline)
                .collect();
            assert_eq!(redacted(&text), lines.concat());

            let with_names = format!(
                "Setting user: privado{newline}--gameDir D:\\x\\Vale Sereno{newline}{text}"
            );
            let safe = redacted(&with_names);
            for hidden in [secret, "privado", "Vale Sereno", "Maria", "203.0.113.7"] {
                assert!(!safe.contains(hidden), "{hidden} em {safe}");
            }
        }
    }
}

/// Centenas de pastas diferentes não multiplicam as regras nem deixam nome à vista.
#[test]
fn muitas_instancias() {
    let lines: Vec<String> = (0..600)
        .map(|n| format!("C:\\Jogos\\Instances\\Aventura {n}\\mods\nAventura {n}\n"))
        .collect();
    let safe = redacted(&lines.concat());
    assert!(!safe.contains("Aventura"));
}

/// Revisão, achado 1: na coluna de versão das listas de mods, quatro números são uma versão.
#[test]
fn versao_de_quatro_numeros_das_listas_fica() {
    for text in [
        "[10:00:00] [main/INFO]: Loading 2 mods:\n\t- jei 15.2.0.20\n\t   \\-- mekanism 10.4.2.16\n[10:00:01] [main/INFO]: x\n",
        "[10:00:00] [main/INFO]: [FabricLoader] Loading 2 mods: jei@7.6.1.71, mekanism@10.4.2.16\n",
        "\tFabric Mods: \n\t\tjei: Just Enough Items 15.2.0.20\n\t\t\tmekanism: Mekanism 10.4.2.16\n\tShaders: x\n",
        "\tMod List: \n\t\tcoretweaks-15.3.3.2-GTNH.jar |JEI |jei |15.2.0.20 |DONE |x\n\t\tnome-comprido-que-o-forge-corta-1.20.1x-15.2.0.20.j|JEI |jei2 |15.2.0.20 |DONE |x\n\tForge: x\n",
        "\tMod List: \n\t\tjei.jar Just Enough Items {jei@7.7.1.110 DONE}\n\tForge: x\n",
        "\t| LCHIJA | jei | 4.16.1.30 | jei_1.12.2-4.16.1.30-x.jar | None |\n",
        "\tUCHIJAAAA\tCoFH{15.2.0.20} [CoFH] (CoFH-15.2.0.20-329.jar) \n",
        "Mods:\n  [✔] mekanism-10.4.2.16\n",
        "{\"cachedFiles\":{\"mods/a\":{\"cachedLocation\":\"mods/coretweaks-15.3.3.2-GTNH.jar\"}}}",
    ] {
        assert_eq!(redacted(text), text);
    }
}

/// O outro lado do achado 1: fora da coluna da versão, e com forma de endereço, é um IP.
#[test]
fn endereco_perto_da_lista_de_mods_some() {
    let table = "\tMod List: \n\t\tjei.jar |JEI |jei |15.2.0.20 |DONE |x\n";
    for (text, expected) in [
        // O mesmo número, fora da lista.
        (
            format!("{table}\tForge: x\nConnecting to 15.2.0.20, 25565\n"),
            format!("{table}\tForge: x\nConnecting to <ip>, 25565\n"),
        ),
        (
            format!("{table}\tServer 203.0.113.7\n- a 203.0.113.7\n"),
            format!("{table}\tServer <ip>\n- a <ip>\n"),
        ),
        // Outra coluna, e a da versão com porta, barra ou arroba.
        (
            "\tMod List: \n\t\ta.jar |Em 203.0.113.7 |a |1.0 |DONE |203.0.113.8\n".to_owned(),
            "\tMod List: \n\t\ta.jar |Em <ip> |a |1.0 |DONE |<ip>\n".to_owned(),
        ),
        (
            "\tMod List: \n\t\ta.jar |A |a |203.0.113.7:25565 |DONE |x\n\t\tb.jar |B |b |/203.0.113.8 |DONE |x\n"
                .to_owned(),
            "\tMod List: \n\t\ta.jar |A |a |<ip>:25565 |DONE |x\n\t\tb.jar |B |b |/<ip> |DONE |x\n"
                .to_owned(),
        ),
        (
            "[10:00:00] [main/INFO]: Loading 1 mods:\n\t- jei 15.2.0.20\n[10:00:00] [Server thread/INFO]: x[/203.0.113.7:51234] entrou\n\t- depois 203.0.113.9\n".to_owned(),
            "[10:00:00] [main/INFO]: Loading 1 mods:\n\t- jei 15.2.0.20\n[10:00:00] [Server thread/INFO]: x[/<ip>:51234] entrou\n\t- depois <ip>\n".to_owned(),
        ),
    ] {
        assert_eq!(redacted(&text), expected);
    }
}

const ACCOUNT: &str = "0e5bd7d8-1b0c-4a3e-9d3f-0123456789ab";

/// Revisão, achado 3: o UUID da conta leva ao nome dela numa consulta pública.
#[test]
fn uuid_da_conta_some() {
    let compact = ACCOUNT.replace('-', "");
    for text in [
        format!("com.mojang.authlib.GameProfile@1f[id={ACCOUNT},name=Inventado_1,properties={{}}]"),
        format!("GameProfile[id={ACCOUNT}, name=Inventado_1, properties={{}}]"),
        format!("GameProfile@1f[id={ACCOUNT},name=<null>,properties={{}}]"),
        format!("Disconnecting UUID {ACCOUNT}"),
        format!("ServerPlayer['Inventado_1'/12, uuid='{ACCOUNT}', l='x']"),
        format!("world/playerdata/{ACCOUNT}.dat"),
        format!(r"world\stats\{ACCOUNT}.json"),
        format!("https://sessionserver.mojang.com/session/minecraft/profile/{compact}"),
    ] {
        let safe = redacted(&format!("{text}\nde novo {ACCOUNT} e {compact}\n"));
        assert!(!safe.contains("0e5bd7d8"), "{safe}");
        assert!(!safe.contains("Inventado"), "{safe}");
    }
    // O do relatório não é de ninguém.
    let report = format!("\tCrash Report UUID: {ACCOUNT}\n");
    assert_eq!(redacted(&report), report);
}

/// Revisão, achado 3: cargos entre colchetes, códigos de cor e jogadores do Bedrock.
#[test]
fn nome_com_cargo_ou_cor_some() {
    let chat = "[10:00:00] [Render thread/INFO]: [System] [CHAT]";
    for line in [
        "<[VIP] Inventado_1> oi",
        "<[VIP][Dono] Inventado_1> oi",
        "<Inventado_1 [Clã]> oi",
        "<§aInventado_1§r> oi",
        "§7[§6VIP§7] §r<§aInventado_1§r> oi",
        "<§aInven§btado_1§r> oi",
        "<\u{1b}[31mInventado_1\u{1b}[0m> oi",
        "§eInventado_1 joined the game",
        "§e[VIP] Inventado_1 left the game",
        "[VIP]Inventado_1 left the game",
        "[VIP] Inventado_1: oi",
        "§7[VIP] §fInventado_1§7 » oi",
        ".Inventado_1 joined the game",
        ".Inventado_1 left the game",
        "<.Inventado_1> oi",
        "There are 2 of a max of 20 players online: .Inventado_1, Outra_2",
    ] {
        for newline in ["\n", "\r\n"] {
            let safe = redacted(&format!("{chat} {line}{newline}fim{newline}"));
            assert!(
                !safe.contains("nventado") && !safe.contains("Inven") && !safe.contains("Outra_2"),
                "{line} → {safe}"
            );
            assert!(safe.contains("<jogador>"), "{line} → {safe}");
            assert!(
                safe.ends_with(&format!("{newline}fim{newline}")),
                "{safe:?}"
            );
        }
    }
    // Um nome curto encostado num código de cor.
    let safe = redacted(&format!("{chat} <§aAna§r> oi\n§bAna caiu\n"));
    assert!(!safe.contains("Ana"), "{safe}");
    // O cargo pode ser outro nome, e continua sumindo.
    let safe = redacted(&format!(
        "Setting user: Outra_2\n{chat} [Outra_2] Inventado_1: oi\n"
    ));
    assert!(
        safe.ends_with("[CHAT] [<jogador>] <jogador>: oi\n"),
        "{safe}"
    );
    // Um mod que escreve no chat não vira jogador no resto do log.
    let safe = redacted(&format!(
        "{chat} [Mapa] Press: J\nat com.example.Compressor\n"
    ));
    assert!(safe.ends_with("\nat com.example.Compressor\n"), "{safe}");
}

/// Revisão, achado 3: o crash report de um jogador sem a lista "All players".
#[test]
fn entity_name_de_jogador_some() {
    for (kind, hidden) in [
        (
            "minecraft:player (net.minecraft.server.level.ServerPlayer)",
            true,
        ),
        ("minecraft:player (net.minecraft.class_3222)", true),
        ("null (net.minecraft.entity.player.EntityPlayerMP)", true),
        (
            "minecraft:zombie (net.minecraft.world.entity.monster.Zombie)",
            false,
        ),
        ("minecraft:player (com.example.DeployerFakePlayer)", false),
    ] {
        for newline in ["\n", "\r\n"] {
            let text = [
                &format!("\tEntity Type: {kind}"),
                "\tEntity ID: 12",
                "\tEntity Name: Inventado_1",
                "Inventado_1",
                "",
            ]
            .join(newline);
            let expected = if hidden {
                text.replace("Inventado_1", "<jogador>")
            } else {
                text.clone()
            };
            assert_eq!(redacted(&text), expected);
        }
    }
}

/// Revisão, achado 3: os discos montados pelo Linux trazem o usuário no caminho.
#[test]
fn usuario_dos_discos_do_linux_some() {
    for (text, expected) in [
        (
            "em /run/media/inventada/Disco/x e inventada",
            "em /run/media/<usuário>/Disco/x e <usuário>",
        ),
        (
            "file:///media/inventada/Disco/x",
            "file:///media/<usuário>/Disco/x",
        ),
        // Pode ser o nome de um disco: some só do caminho.
        (
            "-Dx=/media/jogos/x com jogos",
            "-Dx=/media/<usuário>/x com jogos",
        ),
        ("assets/media/cube/x.png", "assets/media/cube/x.png"),
    ] {
        assert_eq!(redacted(text), expected);
    }
}

fn crowd(count: usize) -> Vec<String> {
    (0..count).map(|n| format!("Pessoa{n:05}")).collect()
}

/// Revisão, achado 6: com milhares de jogadores, a busca dos UUIDs não compilava e eles ficavam.
#[test]
fn uuid_some_com_milhares_de_jogadores() {
    let names = crowd(6000);
    let text = format!(
        "There are 6000 of a max of 9999 players online: {}\nuuid de alguém: {}\n",
        names.join(", "),
        crate::redact::offline_uuid(&names[4321]),
    );
    let safe = redacted(&text);
    assert!(safe.ends_with("\nuuid de alguém: <uuid>\n"));
    assert!(!safe.contains("Pessoa"));
}

/// Revisão, achado 6: o tempo não cresce com linhas × jogadores (antes, minutos em debug).
#[test]
fn muitos_jogadores_e_muitas_linhas_em_pouco_tempo() {
    let names = crowd(500);
    let lines: Vec<String> = (0..4000)
        .map(|n| {
            let name = &names[n % names.len()];
            format!("[10:00:00] [Server thread/INFO]: {name} joined the game\n")
        })
        .collect();
    let text = lines.concat();
    let start = std::time::Instant::now();
    let safe = redacted(&text);
    let elapsed = start.elapsed();
    assert!(!safe.contains("Pessoa"));
    assert!(elapsed.as_secs() < 30, "{elapsed:?}");
}

/// Revisão, achado 8: um nome feito de letras hexadecimais não estraga o hash do `packwiz.json`.
#[test]
fn nome_hexadecimal_nao_estraga_o_hash() {
    let hash = format!("cafe{}CAFE{}", "0".repeat(28), "1".repeat(28));
    let manifest = format!(
        "{{\"packFileHash\":{{\"type\":\"sha256\",\"value\":\"{hash}\"}},\"nota\":\"Cafe\"}}"
    );
    let redactor = learned(&["Setting user: Cafe\n", &manifest]);
    let safe = redact(&manifest, &redactor).unwrap();
    assert_eq!(safe, manifest.replace("\"Cafe\"", "\"<jogador>\""));
    // Fora do manifesto, a troca vale como sempre.
    assert_eq!(redact("0cafe0", &redactor).unwrap(), "0<jogador>0");
}

/// Revisão, achado 6: o que não dá para redigir falha, e nada sai com o dado.
#[test]
fn sem_redacao_segura_nao_ha_copia() {
    let big = "a".repeat(MAX_INPUT + 1);
    let too_large = PlayerRedactError::TooLarge { bytes: big.len() };
    let load = |texts: &[&str]| redactor(texts, RedactionProfile::new()).map(|_| ());
    assert_eq!(load(&["x", &big]), Err(too_large));
    assert_eq!(redact(&big, &learned(&[])), Err(too_large));
    let crowd = crowd(MAX_NAMES + 2).join(" joined the game\n: ");
    assert_eq!(load(&[&crowd]), Err(PlayerRedactError::TooManyNames));
    // Um nome que não cabe em nenhuma expressão, conhecido antes ou só na hora de redigir.
    let huge = format!("Setting user: {}\n", "nome".repeat(200_000));
    assert_eq!(load(&[&huge]), Err(PlayerRedactError::Search));
    assert_eq!(redact(&huge, &learned(&[])), Err(PlayerRedactError::Search));
}
