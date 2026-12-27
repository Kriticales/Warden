//! T29. Os testes de lotes e armazenamento estão no comando do app.

use super::*;

fn at(date: &str) -> SystemTime {
    DateTime::parse_from_rfc3339(date).unwrap().into()
}

fn rule(data: &Observation) -> Option<String> {
    data.classify(
        "mods/a.pw.toml",
        at("2026-10-04T00:00:00Z"),
        &Releases::default(),
    )
    .map(|finding| finding.rule().to_string())
}

#[test]
fn ca_t29_01_omissao_do_hash_prevalece_sobre_projeto_omitido_ou_arquivado() {
    let mut project: Project = serde_json::from_str(include_str!(
        "../../../warden-modrinth/tests/fixtures/http/2026-10-04-project-sodium.json"
    ))
    .unwrap();
    project.status = ProjectStatus::Archived;
    for (response, expected) in [
        (None, "W_MAINT_PROJECT_REMOVED"),
        (Some(&project), "W_MAINT_ARCHIVED"),
    ] {
        for found in [false, true] {
            let data = Observation::from(ModrinthEvidence::new(response, found));
            let finding = data
                .classify(
                    "mods/sodium.pw.toml",
                    SystemTime::UNIX_EPOCH,
                    &Releases::default(),
                )
                .unwrap();
            assert_eq!(
                finding.rule().as_str(),
                if found {
                    expected
                } else {
                    "E_MAINT_FILE_REMOVED"
                }
            );
            assert_eq!(
                finding.severity(),
                if found {
                    Severity::Warning
                } else {
                    Severity::Error
                }
            );
        }
    }
}

#[test]
fn ca_t29_01_estados_da_curseforge_e_arquivo_sem_link_de_download() {
    let mut project = Mod {
        status: 4,
        is_available: true,
        ..Mod::default()
    };
    let mut file = File {
        file_status: 4,
        is_available: true,
        ..File::default()
    };
    assert!(rule(&Observation::curseforge(Some(&project), Some(&file))).is_none());
    for status in [7, 8, 9] {
        project.status = status;
        let expected = if status == 9 {
            "W_MAINT_PROJECT_REMOVED"
        } else {
            "W_MAINT_ARCHIVED"
        };
        let data = Observation::curseforge(Some(&project), Some(&file));
        assert_eq!(rule(&data).as_deref(), Some(expected));
        // Só o estado 8 é "Marcado como abandonado"; o 7 é "Arquivado pelo autor".
        let finding = data
            .classify(
                "mods/a.pw.toml",
                at("2026-10-04T00:00:00Z"),
                &Releases::default(),
            )
            .unwrap();
        let title = if status == 8 {
            "W_MAINT_ABANDONED"
        } else {
            expected
        };
        assert_eq!(finding.title_key(), title);
    }
    project.is_available = false;
    project.status = 4;
    for missing in [None, Some(&project)] {
        assert_eq!(
            rule(&Observation::curseforge(missing, Some(&file))).as_deref(),
            Some("W_MAINT_PROJECT_REMOVED")
        );
        assert_eq!(
            rule(&Observation::curseforge(missing, None)).as_deref(),
            Some("E_MAINT_FILE_REMOVED")
        );
        for status in [5, 6, 7, 8, 12, 4] {
            file.is_available = status != 4;
            file.file_status = status;
            assert_eq!(
                rule(&Observation::curseforge(missing, Some(&file))).as_deref(),
                Some("E_MAINT_FILE_REMOVED")
            );
        }
        file.is_available = true;
    }
}

#[test]
fn conta_meses_de_calendario_do_arquivo_mais_novo_independente_do_minecraft() {
    assert_eq!(POLICY.meses_sem_atualizacao, 18);
    let versions = Releases {
        latest: Some("26.3"),
        order: HashMap::from([("26.3", 0), ("1.21.11", 1), ("1.21.2", 2)]),
    };
    let file = |date: &str, version: &str| File {
        file_date: Some(date.into()),
        game_versions: vec![version.into()],
        is_available: true,
        ..File::default()
    };
    let newest = file("2024-08-31T02:00:00+02:00", "1.21.2");
    let project = Mod {
        is_available: true,
        latest_files: vec![newest.clone(), file("2024-02-01T00:00:00Z", "1.21.11")],
        ..Mod::default()
    };
    let data = Observation::curseforge(Some(&project), Some(&newest));
    let before = at("2026-02-28T00:00:00Z");
    assert!(data.classify("a", before, &Releases::default()).is_none());
    let last = data.classify("a", before, &versions).unwrap();
    assert_eq!(last.rule().as_str(), "I_MAINT_NO_LATEST_MC");
    assert_eq!(last.param("supported"), Some("1.21.11"));
    let after = at("2026-02-28T00:00:01Z");
    assert_eq!(
        data.classify("a", after, &versions)
            .unwrap()
            .rule()
            .as_str(),
        "I_MAINT_STALE"
    );
}
