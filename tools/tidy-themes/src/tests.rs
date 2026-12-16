// std imports
use std::fs::File;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

// third-party imports
use tempfile::tempdir;

// local imports
use super::*;

#[test]
fn sanitize_file_name_replaces_reserved_chars() {
    assert_eq!(
        sanitize_file_name("Paper Crane: Midnight Ink.toml"),
        "Paper Crane - Midnight Ink.toml"
    );
    assert_eq!(sanitize_file_name("What?.toml"), "What-.toml");
    assert_eq!(sanitize_file_name("One Double.toml"), "One Double.toml");
}

#[test]
fn sanitized_name_keeps_alias() {
    assert_eq!(
        kebab_case("Paper Crane: Midnight Ink"),
        kebab_case(&sanitize_file_name("Paper Crane: Midnight Ink"))
    );
}

// Windows cannot create files with reserved characters in their names.
#[cfg(unix)]
#[test]
fn sanitize_theme_file_names_renames_files() {
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("Some: Theme.toml"), "content").unwrap();
    std::fs::write(dir.path().join("Other.toml"), "other").unwrap();

    sanitize_theme_file_names(dir.path()).unwrap();

    assert!(!dir.path().join("Some: Theme.toml").exists());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("Some - Theme.toml")).unwrap(),
        "content"
    );
    assert!(dir.path().join("Other.toml").exists());
}

// Windows cannot create files with reserved characters in their names.
#[cfg(unix)]
#[test]
fn sanitize_theme_file_names_rejects_conflicts() {
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("Some: Theme.toml"), "content").unwrap();
    std::fs::write(dir.path().join("Some - Theme.toml"), "other").unwrap();

    let err = sanitize_theme_file_names(dir.path()).unwrap_err();

    assert!(err.to_string().contains("Conflicting theme file names"));
}

#[test]
fn sanitize_theme_file_names_fails_on_missing_directory() {
    let dir = tempdir().unwrap();

    let err = sanitize_theme_file_names(dir.path().join("missing")).unwrap_err();

    assert!(err.to_string().contains("Failed to read theme directory"));
}

#[test]
fn update_theme_aliases_writes_kebab_case_aliases() {
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("Paper Crane.toml"), "").unwrap();
    std::fs::write(dir.path().join("Night+Day.toml"), "").unwrap();
    std::fs::write(dir.path().join("plain.toml"), "").unwrap();
    std::fs::write(dir.path().join("notes.txt"), "").unwrap();
    let aliases = dir.path().join(".aliases.json");

    update_theme_aliases(dir.path(), &aliases).unwrap();

    let written: BTreeMap<String, String> =
        serde_json::from_str(&std::fs::read_to_string(&aliases).unwrap()).unwrap();
    assert_eq!(
        written,
        BTreeMap::from([
            ("night-plus-day".to_owned(), "Night+Day".to_owned()),
            ("paper-crane".to_owned(), "Paper Crane".to_owned()),
        ])
    );
}

#[test]
fn up_to_date_theme_aliases_are_not_rewritten() {
    let dir = tempdir().unwrap();
    let aliases = dir.path().join(".aliases.json");
    std::fs::copy(repo_themes().join(".aliases.json"), &aliases).unwrap();
    let modified = SystemTime::UNIX_EPOCH + Duration::from_secs(86400);
    File::options()
        .write(true)
        .open(&aliases)
        .unwrap()
        .set_modified(modified)
        .unwrap();

    update_theme_aliases(repo_themes(), aliases.clone()).unwrap();

    assert_eq!(
        std::fs::metadata(&aliases).unwrap().modified().unwrap(),
        modified
    );
}

#[test]
fn committed_theme_file_names_are_sanitized() {
    let names = file_names(&repo_themes());
    assert!(names.iter().any(|name| name.ends_with(THEME_EXTENSION)));
    for name in &names {
        assert_eq!(&sanitize_file_name(name), name);
    }
}

/// Returns the directory of the themes in the repository.
fn repo_themes() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/themes")
}

/// Returns the sorted names of the files in a directory.
fn file_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}
