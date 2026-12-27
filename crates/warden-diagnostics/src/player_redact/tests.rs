use super::*;

const PERSONAL: &str = include_str!("../../tests/corpus-player/dados-pessoais.log");

fn redacted(text: &str) -> String {
    redact(text, &redactor(&[text], RedactionProfile::new()))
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
    let redactor = redactor(&[log, crash, launcher], RedactionProfile::new());
    assert_eq!(
        redact(crash, &redactor),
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
