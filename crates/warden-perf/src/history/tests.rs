//! SPEC T33, inclusive a tabela de casos sobre as linhas gravadas pela L-10.
use proptest::prelude::*;
use serde_json::json;

use super::*;

fn line(tree: &str, seconds: u32) -> Line {
    serde_json::from_value(json!({
        "sessao": format!("{tree}-{seconds}"), "modo":"normal",
        "carregou_ms": seconds * 1000, "ram_pico_mb":null, "heap_pico_mb":null,
        "perfil":{"id":"default","assinatura":"ajustes"},
        "computador":"pc", "arvore":tree, "primeira_abertura":false, "resultado":"closedNormally"
    }))
    .unwrap()
}

fn versions(names: &[&str]) -> Vec<Version> {
    names
        .iter()
        .map(|name| Version {
            version: (*name).into(),
            date: "2026-10-02".into(),
            tree: Some((*name).into()),
        })
        .collect()
}

fn run(lines: &[Line]) -> PerfHistory {
    compare(
        lines,
        &versions(&["1.4.2", "1.4.3", "1.5.0"]),
        Some("agora"),
        "default",
        "pc",
        None,
    )
}

#[test]
fn ca_t33_02_exclui_uma_vez_por_motivo_e_separa_arvores() {
    let mut lines: Vec<_> = (1..=11).map(|s| line("1.4.2", s)).collect();
    lines[0].modo = Mode::Performance;
    lines[1].modo = Mode::Server;
    lines[2].computador = Some("outro".into());
    lines[3].carregou_ms = None;
    lines[4].primeira_abertura = true;
    lines[5].perfil.assinatura = Some("outros ajustes".into());
    lines[6].arvore = Some("agora".into());
    lines[7].arvore = Some("outra alteração".into());
    lines[8].tick_medio_ms = Some(33.0);
    lines[9].ram_pico_mb = Some(4200);
    let result = run(&lines);
    let p = &result.versions[0];
    assert_eq!(p.load_time.tests, 3);
    assert_eq!(p.load_time.median, Some(10_000.0));
    assert_eq!(p.tick.tests, 1);
    assert_eq!(p.memory.median, Some(4200.0));
    assert_eq!(result.now.unwrap().load_time.median, Some(7000.0));
    let e = result.excluded;
    assert_eq!(
        (
            e.performance,
            e.other_mode,
            e.machine,
            e.not_loaded,
            e.first_launch,
            e.profiles[0].tests,
            e.unsaved
        ),
        (1, 1, 1, 1, 1, 1, 1)
    );
}

#[test]
fn ca_t33_03_compara_com_a_anterior_com_testes() {
    for (seconds, few, metric) in [
        (vec![125, 128], false, Some(Metric::LoadTime)),
        (vec![125], true, None),
        (vec![110, 112], false, None),
    ] {
        let mut lines: Vec<_> = [100, 104, 98].map(|s| line("1.4.2", s)).into();
        lines.extend(seconds.iter().map(|&s| line("1.5.0", s)));
        for l in &mut lines {
            l.ram_pico_mb = Some(if l.arvore.as_deref() == Some("1.4.2") {
                5120
            } else {
                5530
            });
        }
        let result = run(&lines);
        assert_eq!(result.versions[1].load_time.tests, 0);
        let c = result.versions[2].comparison.as_ref().unwrap();
        assert_eq!(c.version, "1.4.2");
        assert_eq!((c.few, c.heavier), (few, metric));
    }
}

/// SPEC T33: alterações não salvas aparecem à parte e nunca recebem o aviso de mais pesada.
#[test]
fn alteracoes_nao_salvas_ficam_sem_veredito() {
    let lines = [
        line("1.4.2", 100),
        line("1.4.2", 102),
        line("agora", 200),
        line("agora", 210),
    ];
    let now = run(&lines).now.unwrap();
    assert_eq!(now.load_time.median, Some(205_000.0));
    assert!(now.comparison.is_none());
}

#[test]
fn separa_quem_travou_de_quem_fechou_e_o_perfil_de_referencia_e_o_do_ultimo_que_carregou() {
    let mut crashed = line("1.4.2", 1);
    crashed.carregou_ms = None;
    crashed.resultado = Outcome::Crashed;
    // Ajustes novos que ainda não carregaram não escondem os testes dos ajustes anteriores.
    crashed.perfil.assinatura = Some("ajustes novos".into());
    let mut stopped = line("1.4.2", 2);
    stopped.carregou_ms = None;
    stopped.resultado = Outcome::StoppedByUser;
    let mut shaders = line("1.4.2", 3);
    shaders.perfil = lines::Profile {
        id: "s".into(),
        nome: Some("Shaders".into()),
        assinatura: Some("outra".into()),
    };
    let report = run(&[line("1.4.2", 100), shaders, crashed, stopped]);
    assert_eq!(report.versions[0].load_time.tests, 1);
    assert!(report.profile_tested);
    let excluded = report.excluded;
    assert_eq!((excluded.crashed, excluded.not_loaded), (1, 1));
    let profile = &excluded.profiles[0];
    assert_eq!(
        (profile.id.as_str(), profile.name.as_str(), profile.tests),
        ("s", "Shaders", 1)
    );
}

#[test]
fn o_percentual_e_o_mesmo_do_resto_do_app() {
    // 126,5 s contra 100 s: 26% (para baixo), como no bloco de Problemas.
    let lines = [
        line("1.4.2", 100),
        line("1.4.2", 100),
        line("1.5.0", 125),
        line("1.5.0", 128),
    ];
    let report = run(&lines);
    let comparison = report.versions[2].comparison.as_ref().unwrap();
    assert_eq!(comparison.percent, Some(26));
}

#[test]
fn perfil_sem_teste_que_carregou_nao_tem_referencia() {
    let report = compare(
        &[line("1.4.2", 100)],
        &versions(&["1.4.2"]),
        None,
        "pc-fraco",
        "pc",
        None,
    );
    assert!(!report.profile_tested);
    assert_eq!(report.profile, "pc-fraco");
    assert_eq!(report.excluded.profiles[0].id, "default");
}

#[test]
fn janela_e_resultado_da_sessao_preservam_a_referencia() {
    let mut saved = versions(&["1.4.2", "1.5.0"]);
    saved.extend(versions(&["2"; 11]));
    let mut lines = [
        line("1.4.2", 100),
        line("1.4.2", 102),
        line("1.5.0", 101),
        line("1.5.0", 102),
    ];
    for l in &mut lines {
        l.tick_medio_ms = Some(if l.arvore.as_deref() == Some("1.4.2") {
            20.0
        } else {
            25.0
        });
    }
    let report = compare(&lines, &saved, None, "outro", "pc", Some("1.5.0-101"));
    assert_eq!(report.versions.len(), 12);
    let p = &report.versions[0];
    assert!(p.selected);
    assert_eq!(p.comparison.as_ref().unwrap().heavier, Some(Metric::Tick));
}

#[test]
fn ignora_linhas_quebradas_sem_perder_as_seguintes() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("perf.jsonl");
    assert!(read(&file).unwrap().is_empty());
    let valid = r#"{"sessao":"s","modo":"normal","computador":null,"perfil":{"id":"default","assinatura":null},"arvore":null,"primeira_abertura":true,"resultado":"crashed"}"#;
    let mut bytes = vec![255; 100_000];
    bytes.extend(
        format!(
            "\n{valid}\n{{}}\n{}\n{valid}\n{{",
            valid.replace("normal", "futuro")
        )
        .as_bytes(),
    );
    std::fs::write(&file, bytes).unwrap();
    assert_eq!(read(&file).unwrap().len(), 2);
}

proptest! {
    #[test]
    fn mediana_independe_da_ordem_e_repetir_as_amostras_nao_a_altera(
        seconds in prop::collection::vec(1u32..1000,1..40)
    ) {
        let mut lines:Vec<_>=seconds.iter().map(|&s| line("1.4.2",s)).collect();
        let first=run(&lines).versions[0].load_time.median;
        lines.extend(seconds.iter().rev().map(|&s| line("1.4.2",s)));
        prop_assert_eq!(first,run(&lines).versions[0].load_time.median);
    }
}
