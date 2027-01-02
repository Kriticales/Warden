//! Propriedades da redação (ARCHITECTURE §9.4) e da análise com entradas aleatórias.
//!
//! - Nenhum texto aleatório faz um segredo conhecido sobreviver: nome de usuário, jogador,
//!   computador (4+ caracteres, em qualquer lugar, sem diferenciar maiúsculas), chave do cofre,
//!   UUID do jogador, IP e e-mail inseridos em posições aleatórias.
//! - A redação nunca entra em pânico e é idempotente nos dados pessoais.
//! - A análise de qualquer texto nunca entra em pânico e todo achado tem evidência que aponta uma
//!   linha existente.

use std::fmt::Write as _;

use proptest::prelude::*;
use secrecy::SecretString;
use warden_diagnostics::redact::offline_uuid;
use warden_diagnostics::{AnalysisContext, Evidence, RedactionProfile, Redactor, analyze_text};
use warden_launcher::OfflineProfile;

/// Nome com letras acentuadas, 4 a 12 caracteres, que não aparece nos marcadores.
fn name() -> impl Strategy<Value = String> {
    "[A-Za-zÁÉÍÓÚÃÕÇáéíóúãõç][a-záéíóúãõç0-9]{3,11}".prop_filter(
        "não pode ser parte de um marcador",
        |name| {
            let lower = name.to_lowercase();
            ![
                "<usuário>",
                "<jogador>",
                "<computador>",
                "<segredo>",
                "<email>",
                "<uuid>",
                "<ip>",
            ]
            .iter()
            .any(|marker| marker.contains(&lower))
        },
    )
}

/// Todo caractere fora do ASCII e o espaço em porcentagem UTF-8.
fn percent_encoded(text: &str, keep_accents: bool) -> String {
    let mut encoded = String::new();
    for character in text.chars() {
        if character == ' ' || (!keep_accents && !character.is_ascii()) {
            for byte in character.to_string().bytes() {
                // Escrever numa `String` não falha.
                let _ = write!(encoded, "%{byte:02X}");
            }
        } else {
            encoded.push(character);
        }
    }
    encoded
}

/// Desfaz a porcentagem, como quem recebe o texto pode fazer.
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::new();
    let mut position = 0;
    while position < bytes.len() {
        let escaped = (bytes[position] == b'%')
            .then(|| text.get(position + 1..position + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        decoded.push(escaped.unwrap_or(bytes[position]));
        position += if escaped.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn noise() -> impl Strategy<Value = String> {
    proptest::collection::vec(any::<char>(), 0..40).prop_map(|chars| chars.into_iter().collect())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn nenhum_segredo_conhecido_sobrevive(
        user in name(),
        player in name(),
        computer in name(),
        secret in "[A-Za-z0-9$./_-]{16,40}",
        octets in (1u8..=223, 0u8..=255, 0u8..=255, 1u8..=254),
        pieces in proptest::collection::vec(noise(), 8),
        upper in any::<bool>(),
    ) {
        prop_assume!(octets.0 != 127);
        let ip = format!("{}.{}.{}.{}", octets.0, octets.1, octets.2, octets.3);
        let uuid = offline_uuid(&player);
        let email = format!("{}@exemplo.com.br", user.to_lowercase().replace(|c: char| !c.is_ascii_alphanumeric(), "x"));
        let shown_user = if upper { user.to_uppercase() } else { user.clone() };
        let text = format!(
            "{}C:\\Users\\{shown_user}\\AppData{}Setting user: {player}{} {computer} {}{secret}{} {ip} {}{uuid}{} {email} {}",
            pieces[0], pieces[1], pieces[2], pieces[3], pieces[4], pieces[5], pieces[6], pieces[7],
        );
        let profile = RedactionProfile::new()
            .with_username(&user)
            .with_player(&player)
            .with_computer_name(&computer)
            .with_secret(&SecretString::from(secret.clone()));
        let output = Redactor::new(profile).redact(&text).text;
        let lower = output.to_lowercase();
        for known in [&user, &player, &computer] {
            prop_assert!(!lower.contains(&known.to_lowercase()), "{known:?} sobrou em {output:?}");
        }
        prop_assert!(!output.contains(&secret), "segredo sobrou em {output:?}");
        prop_assert!(!lower.contains(&uuid), "uuid sobrou em {output:?}");
        prop_assert!(!output.contains(&format!(" {ip} ")), "ip sobrou em {output:?}");
        prop_assert!(!output.contains(&email), "e-mail sobrou em {output:?}");
    }

    /// O UUID que o launcher entrega em cada faixa do jogo (ADR-0350) some só com o nome, também
    /// onde o texto não diz de quem ele é (`world/playerdata/<uuid>.dat`).
    #[test]
    fn uuids_do_launcher_sao_redigidos(player in "[A-Za-z0-9_]{3,16}") {
        let redactor = Redactor::new(RedactionProfile::new().with_player(&player));
        let profile = OfflineProfile::from_name(&player).unwrap();
        // 1.7.10, 1.19.2 e 26.4.1: uma versão de cada regra de skin.
        for release in ["2014-05-14T17:29:23", "2022-08-05T11:57:05", "2026-12-17T14:36:40"] {
            let uuid = profile.uuid(release);
            for shown in [uuid.hyphenated(), uuid.simple()] {
                let output = redactor.redact(&format!("playerdata/{shown}.dat")).text;
                prop_assert!(!output.contains(&shown), "uuid sobrou em {output:?}");
            }
        }
    }

    #[test]
    fn nome_com_espaco_e_acento_some_em_cada_codificacao(
        first in name(),
        last in name(),
        known in any::<bool>(),
        slash in prop_oneof![Just("/"), Just("\\"), Just("\\\\"), Just("%5C"), Just("%2F")],
    ) {
        let user = format!("{first} {last}");
        let profile = if known {
            RedactionProfile::new().with_username(&user)
        } else {
            RedactionProfile::new()
        };
        let redactor = Redactor::new(profile);
        for form in [user.clone(), percent_encoded(&user, true), percent_encoded(&user, false)] {
            let text = format!("Source=C:{slash}Users{slash}{form}{slash}x.jar; {form} saiu");
            let output = percent_decoded(&redactor.redact(&text).text);
            for part in [&first, &last] {
                prop_assert!(!output.contains(part.as_str()), "{part:?} sobrou em {output:?}");
            }
        }
    }

    #[test]
    fn redacao_nunca_falha_e_e_idempotente(text in noise(), user in name()) {
        let redactor = Redactor::new(RedactionProfile::new().with_username(&user));
        let once = redactor.redact(&text).text;
        let twice = redactor.redact(&once).text;
        prop_assert!(!once.to_lowercase().contains(&user.to_lowercase()));
        prop_assert!(!twice.to_lowercase().contains(&user.to_lowercase()));
    }

    #[test]
    fn analise_de_texto_qualquer_tem_evidencia_valida(
        lines in proptest::collection::vec(
            prop_oneof![
                noise(),
                Just("---- Minecraft Crash Report ----".to_owned()),
                Just("Description: Ticking entity".to_owned()),
                Just("java.lang.OutOfMemoryError: Java heap space".to_owned()),
                Just("\t - Mod 'A' (a) 1.0 requires any version of b, which is missing!".to_owned()),
                Just("Caused by: java.lang.NullPointerException".to_owned()),
                Just("\tat TRANSFORMER/x@1/net.X.m(X.java:1)".to_owned()),
                Just("Mod a requires b 1.0 or above".to_owned()),
                Just("Currently, b is not installed".to_owned()),
                Just("<log4j:Message><![CDATA[Couldn't place player in world]]></log4j:Message>".to_owned()),
            ],
            0..60,
        ),
    ) {
        let text = lines.join("\n");
        let analysis = analyze_text("x.log", &text, &AnalysisContext::default()).unwrap();
        let count = text.split('\n').count();
        for entry in &analysis.findings {
            prop_assert!(!entry.finding.evidence().is_empty());
            for evidence in entry.finding.evidence() {
                let Evidence::Log { file, line, .. } = evidence else {
                    return Err(TestCaseError::fail("evidência sem log"));
                };
                prop_assert_eq!(file.as_str(), "x.log");
                prop_assert!(*line >= 1 && (*line as usize) <= count);
            }
        }
    }
}

#[test]
fn ca_t14_04_maria_jogador_ip_e_chave_nao_aparecem() {
    // Segredos inventados ficam em tests/fixtures/redacao/segredos.toml, lidos em tempo de
    // execução: embutidos no executável de testes, disparavam a heurística do antivírus.
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/redacao/segredos.toml");
    let table: toml::Table = toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let key = table["chave_curseforge"].as_str().unwrap();
    let log = table["log_sem_perfil"]
        .as_str()
        .unwrap()
        .replace("{chave}", key);
    // Sem perfil: tudo vem do próprio texto (como num log de outro computador).
    let output = Redactor::new(RedactionProfile::new()).redact(&log).text;
    for secret in ["Maria", "Steve_BR", "192.168.0.15", &key[..7]] {
        assert!(!output.contains(secret), "{secret} sobrou: {output}");
    }
}

/// Uma linha de senha: três pedaços com espaço, letras e sinais. As aspas ficam de fora porque
/// têm regra própria, e o `#` e o `//`, porque depois de um espaço começam um comentário.
fn password() -> impl Strategy<Value = String> {
    "[A-Za-z0-9!@$%&*+.,;\\[\\]{}_-]{4,8}( [A-Za-z0-9!@$%&*+.,;\\[\\]{}_-]{4,8}){2}"
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn senha_de_config_some_em_cada_forma_e_as_linhas_ficam(
        secret in password(),
        indent in " {0,6}",
        end in prop_oneof![Just("\n"), Just("\r\n")],
        // Um texto qualquer depois da chave: as linhas continuam as mesmas.
        broken in noise(),
    ) {
        let redactor = Redactor::new(RedactionProfile::new());
        for form in [
            format!("{indent}password = {secret}"),
            format!("{indent}S:password={secret}"),
            format!("{indent}rcon-password: {secret} # nota"),
            format!("{indent}password:{end}{indent}  {secret}"),
            format!("{indent}password:{end}{indent}- {secret}"),
            format!("{indent}password: |{end}{indent}  {secret}{end}{indent}  {secret}"),
            format!("{indent}S:password <{end}{indent}    {secret}{end}{indent} >"),
            format!("{indent}password=\\{end}{secret}"),
        ] {
            let text = format!("antes: 1{end}{form}{end}{indent}depois: 2{end}");
            let output = redactor.redact(&text).text;
            for part in secret.split(' ') {
                prop_assert!(!output.contains(part), "{part:?} sobrou em {output:?}");
            }
            // Quem numera as linhas depende disso.
            prop_assert_eq!(output.lines().count(), text.lines().count());
            let first = format!("antes: 1{end}");
            prop_assert!(output.starts_with(&first), "{output:?}");
            let kept = format!("{end}{indent}depois: 2{end}");
            prop_assert!(output.ends_with(&kept), "{output:?}");
        }
        let text = format!("password:{broken}\n{broken}\n  {broken}\\\n- {broken}");
        let output = redactor.redact(&text).text;
        prop_assert_eq!(output.matches('\n').count(), text.matches('\n').count());
    }
}
