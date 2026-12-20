use crate::support::termframe::{Termframe, has_line};

#[test]
fn themes_are_listed_and_filtered_by_tags() {
    let all = Termframe::new(["--list-themes"]).stdout();
    assert!(has_line(&all, "one-double"), "{all}");
    let output = Termframe::new(["--list-themes=dark,light"]).stdout();
    assert!(has_line(&output, "one-double"), "{output}");
    assert!(output.lines().count() < all.lines().count(), "{output}");
}

#[test]
fn theme_filters_reject_unknown_tags() {
    for option in [
        "--list-themes=dark,missing",
        "--list-syntax-themes=dark,missing",
    ] {
        let output = Termframe::new([option]).run();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains("invalid value 'missing'"), "{error}");
    }
}

#[test]
fn syntax_themes_are_listed() {
    let output = Termframe::new(["--list-syntax-themes"]).stdout();
    assert!(has_line(&output, "adwaita-dark"), "{output}");
}

#[test]
fn syntax_themes_are_filtered_by_tags() {
    let output = Termframe::new(["--list-syntax-themes=light"]).stdout();
    assert!(has_line(&output, "adwaita-light"), "{output}");
    assert!(!has_line(&output, "adwaita-dark"), "{output}");
    let output = Termframe::new(["--list-syntax-themes=dark,light"]).stdout();
    assert!(has_line(&output, "adwaita-dark"), "{output}");
}

#[test]
fn window_styles_are_listed() {
    let output = Termframe::new(["--list-window-styles"]).stdout();
    assert!(has_line(&output, "macos"), "{output}");
    assert!(has_line(&output, "macos-sequoia"), "{output}");
}
