use crate::support::termframe::Termframe;

#[test]
fn builtin_glyphs_help_has_a_short_summary_and_long_details() {
    let short = Termframe::new(["--help"]).stdout();
    let summary = short
        .lines()
        .find(|line| line.contains("--builtin-glyphs"))
        .unwrap();
    assert!(summary.ends_with("[default: true]"), "{summary}");
    assert!(!short.contains("Set to false to render these characters using fonts."));

    let long = Termframe::new(["--help=long"]).stdout();
    let details = long
        .split_once("--builtin-glyphs")
        .unwrap()
        .1
        .split_once("--bold-font-weight")
        .unwrap()
        .0;
    assert!(
        details.contains("supported geometric symbols as shapes"),
        "{details}"
    );
    assert!(
        details.contains("Set to false to render these characters using fonts."),
        "{details}"
    );
}

#[test]
fn help_shows_usage() {
    let output = Termframe::new(["--help"]).stdout();
    assert!(output.contains("Usage:"), "{output}");
    assert!(output.contains("--list-themes"), "{output}");
}

#[test]
fn shell_completions_are_printed() {
    let output = Termframe::new(["--shell-completions", "zsh"]).stdout();
    assert!(output.starts_with("#compdef termframe"), "{output}");
    assert!(output.contains("--font-size"), "{output}");
}

#[test]
fn man_page_is_printed() {
    let output = Termframe::new(["--man-page"]).stdout();
    assert!(output.contains(".TH termframe 1"), "{output}");
}

#[cfg(unix)]
#[test]
fn no_source_with_interactive_stdin_shows_help() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("interactive.toml");
    std::fs::write(&config, "[terminal]\nwidth = 104\n[font]\nsize = 23\n").unwrap();
    let args = ["--config", config.to_str().unwrap(), "--font-size", "27"];
    let output = Termframe::new(args).interactive_stdout();
    assert!(output.contains("[default: 104]"));
    let font_size = output
        .lines()
        .find(|line| line.contains("--font-size"))
        .unwrap();
    assert!(font_size.contains("[default: 23]"), "{font_size}");
    assert_eq!(
        output,
        Termframe::new(["--help"].into_iter().chain(args)).stdout()
    );
}

#[test]
fn config_reset_and_file_order_set_help_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.toml");
    let second = dir.path().join("second.toml");
    std::fs::write(&first, "[terminal]\nwidth = 93\n[font]\nsize = 27\n").unwrap();
    std::fs::write(&second, "[terminal]\nwidth = 104\n").unwrap();

    let first = first.to_str().unwrap();
    let second = second.to_str().unwrap();
    let help = |args: &[&str]| Termframe::new(args).stdout();
    let attached_first = format!("--config={first}");
    let layered = help(&[
        attached_first.as_str(),
        "--config",
        second,
        "--help=long",
        "--",
        "echo",
        "--config",
        "missing.toml",
    ]);
    assert!(layered.contains("[default: 104]"));
    assert!(layered.contains("[default: 27]"));
    let reset = help(&[
        "--config", first, "--config", "-", "--config", second, "--help", "--", "echo",
    ]);
    assert!(reset.contains("[default: 104]"));
    assert!(!reset.contains("[default: 27]"));
    let man = Termframe::new(["--config", second, "--man-page"]).stdout();
    assert!(man.contains("[default: 104]"), "{man}");
}

#[cfg(windows)]
#[test]
fn help_accepts_a_forwarded_argument_with_an_unpaired_surrogate() {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};

    let args = [
        OsString::from("--help"),
        OsString::from("--"),
        OsString::from("echo"),
        OsString::from_wide(&[0xd800]),
    ];
    let output = Termframe::new(args).stdout();
    assert!(output.contains("Usage:"));
}

#[test]
fn output_help_groups_formats_and_explains_density() {
    let help = Termframe::new(["-h"]).stdout();
    assert_eq!(help, Termframe::new(["--help"]).stdout());
    let output = help.split_once("Output Options:").unwrap().1;
    let (general, formats) = output.split_once("SVG Options:").unwrap();
    let (svg, png) = formats.split_once("PNG Options:").unwrap();
    assert!(
        general.contains("--format <FORMAT>")
            && general.contains("--output")
            && general.contains(".png")
    );
    assert!(
        svg.contains("--embed-fonts")
            && svg.contains("--subset-fonts")
            && svg.contains("--var-palette")
    );
    for (flag, default) in [("--scale", "2"), ("--base-dpi", "72")] {
        let line = png.lines().find(|line| line.contains(flag)).unwrap();
        assert!(line.ends_with(&format!("[default: {default}]")), "{line}");
    }
    let long = Termframe::new(["--help=long"]).stdout();
    assert!(long.contains("144 DPI"));
    assert!(long.contains(".png"));
}
