use schemars::json_schema;

use super::*;

#[test]
fn check_reports_missing_and_stale_files_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.schema.json");
    let schemas = [("config.schema.json", json_schema!({"type": "object"}))];

    let error = check_schemas(dir.path(), &schemas).unwrap_err();
    assert!(error.to_string().contains("read "));
    assert!(!path.exists());

    let before = b"{}\n";
    fs::write(&path, before).unwrap();
    let error = check_schemas(dir.path(), &schemas).unwrap_err();
    assert!(error.to_string().contains("out of date"));
    assert_eq!(fs::read(&path).unwrap(), before);

    write_schemas(dir.path(), &schemas).unwrap();
    check_schemas(dir.path(), &schemas).unwrap();
}

#[test]
fn staging_failure_preserves_all_existing_outputs_and_allows_retry() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("config.schema.json");
    let second = dir.path().join("theme.schema.json");
    let before = b"{}\n";
    fs::write(&first, before).unwrap();
    fs::write(&second, before).unwrap();
    let schemas = [
        ("config.schema.json", json_schema!({"type": "object"})),
        (
            "missing/theme.schema.json",
            json_schema!({"type": "object"}),
        ),
    ];

    let error = write_schemas(dir.path(), &schemas).unwrap_err();
    assert!(error.to_string().contains("stage "));
    assert_eq!(fs::read(&first).unwrap(), before);
    assert_eq!(fs::read(&second).unwrap(), before);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);

    let schemas = [
        ("config.schema.json", json_schema!({"type": "object"})),
        ("theme.schema.json", json_schema!({"type": "object"})),
    ];
    write_schemas(dir.path(), &schemas).unwrap();
    check_schemas(dir.path(), &schemas).unwrap();
}

#[test]
fn command_generates_and_checks_all_schemas() {
    let dir = tempfile::tempdir().unwrap();
    let error = run(dir.path(), Some("--unknown")).unwrap_err();
    assert!(error.to_string().contains("unknown argument"));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);

    run(dir.path(), None).unwrap();
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
    run(dir.path(), Some("--check")).unwrap();

    let path = dir.path().join("config.schema.json");
    let stale = b"{}\n";
    fs::write(&path, stale).unwrap();
    let error = run(dir.path(), Some("--check")).unwrap_err();
    assert!(error.to_string().contains("out of date"));
    assert_eq!(fs::read(&path).unwrap(), stale);
}

#[test]
fn publish_reports_a_blocked_destination_and_can_retry() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("config.schema.json");
    let blocked = dir.path().join("theme.schema.json");
    let last = dir.path().join("window-style.schema.json");
    let schemas = [
        ("config.schema.json", json_schema!({"type": "object"})),
        ("theme.schema.json", json_schema!({"type": "object"})),
        ("window-style.schema.json", json_schema!({"type": "object"})),
    ];

    let nonexistent = dir.path().join("missing");
    let error = write_schemas(&nonexistent, &schemas).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("create schema staging directory")
    );

    let before = b"{}\n";
    fs::write(&first, before).unwrap();
    fs::write(&last, before).unwrap();
    fs::create_dir(&blocked).unwrap();

    let error = write_schemas(dir.path(), &schemas).unwrap_err();
    assert!(error.to_string().contains("replace "));
    check_schemas(dir.path(), &schemas[..1]).unwrap();
    assert!(blocked.is_dir());
    assert_eq!(fs::read(&last).unwrap(), before);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);

    fs::remove_dir(&blocked).unwrap();
    write_schemas(dir.path(), &schemas).unwrap();
    check_schemas(dir.path(), &schemas).unwrap();
}
