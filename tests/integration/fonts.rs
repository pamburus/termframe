use crate::support::termframe::{Termframe, has_line, repo_file};

#[test]
fn fonts_are_listed() {
    let output = Termframe::new(["--list-fonts"]).stdout();
    assert!(has_line(&output, "JetBrains Mono"), "{output}");
}

#[test]
fn unconfigured_font_uses_generic_metrics() {
    let (svg, errors) = Termframe::new(["--mode", "dark", "--font-family", "Unconfigured Font"])
        .stdin_file("assets/test/input/sample.ansi")
        .success();
    assert!(svg.contains(r#"font-family="Unconfigured Font""#), "{svg}");
    assert!(errors.contains("using generic metrics instead"), "{errors}");
}

#[test]
fn unconfigured_font_uses_metrics_of_fallback_font() {
    let (svg, errors) = Termframe::new([
        "--mode",
        "dark",
        "--font-family",
        "Unconfigured Font",
        "JetBrains Mono",
    ])
    .stdin_file("assets/test/input/sample.ansi")
    .success();
    assert!(
        svg.contains(r#"font-family="Unconfigured Font, JetBrains Mono""#),
        "{svg}"
    );
    assert!(
        errors.contains(r#"using metrics of font family "JetBrains Mono" instead"#),
        "{errors}"
    );
}

#[test]
fn font_glyphs_replace_builtin_glyphs() {
    // The golden output is rendered with the built-in glyphs.
    let builtin = std::fs::read_to_string(repo_file("assets/test/output/dark/glyphs.svg")).unwrap();
    let font = Termframe::new(["--mode", "dark", "--builtin-glyphs", "false"])
        .stdin_file("assets/test/input/glyphs.ansi")
        .stdout();
    assert!(font.matches("<path").count() < builtin.matches("<path").count());
}

#[test]
fn embedded_fonts_are_subset() {
    let render = |subset: &str| {
        Termframe::new([
            "--mode",
            "dark",
            "-W",
            "80",
            "-H",
            "24",
            "--embed-fonts",
            "true",
            "--subset-fonts",
            subset,
        ])
        .stdin_file("assets/test/input/sample.ansi")
        .stdout()
    };
    let subset = render("true");
    assert!(subset.contains("@font-face"), "{subset}");
    assert!(subset.contains("data:font/"), "{subset}");
    assert!(subset.len() < render("false").len());
}
