use base64::prelude::*;
use termframe::font::{FontFile, Location};
use url::Url;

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
    let dir = tempfile::tempdir().unwrap();
    let config = local_font_config(dir.path(), &repo_file(LOCAL_FONT));
    let (svg, errors) = Termframe::new([
        "--mode",
        "dark",
        "--font-family",
        "Unconfigured Font",
        "Fixture Mono",
        "--config",
    ])
    .arg(config)
    .stdin_file("assets/test/input/sample.ansi")
    .success();
    assert!(
        svg.contains(r#"font-family="Unconfigured Font, Fixture Mono""#),
        "{svg}"
    );
    assert!(
        errors.contains(r#"using metrics of font family "Fixture Mono" instead"#),
        "{errors}"
    );
}

#[test]
fn font_glyphs_replace_builtin_glyphs() {
    // The golden output is rendered with the built-in glyphs.
    let builtin = std::fs::read_to_string(repo_file("assets/test/output/dark/glyphs.svg")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let config = local_font_config(dir.path(), &repo_file(LOCAL_FONT));
    let font = Termframe::new([
        "--mode",
        "dark",
        "--builtin-glyphs",
        "false",
        "--embed-fonts",
        "true",
        "--font-family",
        "Fixture Mono",
        "--config",
    ])
    .arg(config)
    .stdin_file("assets/test/input/glyphs.ansi")
    .stdout();
    assert!(font.matches("<path").count() < builtin.matches("<path").count());
    assert!(font.contains('█'), "{font}");
    assert!(font.contains("font-family=\"Fixture Mono\""), "{font}");
    assert!(font.contains("data:font/"), "{font}");
}

#[test]
fn embedded_fonts_are_subset() {
    assert_variable_subset(LOCAL_FONT);
}

#[test]
fn embedded_variable_subset_keeps_legacy_cmap_and_long_gvar_offsets() {
    assert_variable_subset("assets/test/input/fonts/TestVariableLegacy.ttf");
}

fn assert_variable_subset(fixture: &str) {
    let dir = tempfile::tempdir().unwrap();
    let config = local_font_config(dir.path(), &repo_file(fixture));
    let input = dir.path().join("input.txt");
    std::fs::write(&input, "A\x1b[1mA\x1b[0m").unwrap();
    let svg = Termframe::new([
        "--embed-fonts",
        "true",
        "--subset-fonts",
        "true",
        "--font-family",
        "Fixture Mono",
        "--config",
    ])
    .arg(&config)
    .stdin_file(input)
    .stdout();
    assert_eq!(svg.matches("@font-face").count(), 1);
    let bytes = embedded_font_bytes(&svg);
    let file = FontFile::load_bytes(&bytes, Location::from("subset.ttf")).unwrap();
    let mut font = file.font().unwrap();
    assert!(font.has_char('A'));
    assert!(!font.has_char('Q'));

    assert!(svg.contains("font-weight: 100 800"));
    assert!(svg.contains(r#"font-weight="bold""#));
    let mut face = ttf_parser::Face::parse(&bytes, 0).unwrap();
    let glyph = face.glyph_index('A').unwrap();
    let weight = ttf_parser::Tag::from_bytes(b"wght");
    face.set_variation(weight, 400.0).unwrap();
    let regular = face.glyph_bounding_box(glyph).unwrap();
    face.set_variation(weight, 700.0).unwrap();
    let bold = face.glyph_bounding_box(glyph).unwrap();
    assert_eq!((regular.x_min, regular.x_max), (100, 500));
    // avar maps weight 700 to half the maximum outline delta.
    assert_eq!((bold.x_min, bold.x_max), (80, 520));
}

#[test]
fn font_file_load_uses_supplied_agent_config() {
    use ureq::{
        Error, Proxy,
        unversioned::{
            resolver::DefaultResolver,
            transport::{ConnectionDetails, Connector},
        },
    };

    const CHILD: &str = "TERMFRAME_TEST_SUPPLIED_AGENT_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "fonts::font_file_load_uses_supplied_agent_config",
            ])
            .env(CHILD, "1")
            .env("HTTPS_PROXY", "http://environment-proxy:8080")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
        return;
    }

    #[derive(Debug)]
    struct CheckProxy;

    impl Connector for CheckProxy {
        type Out = ();

        fn connect(
            &self,
            details: &ConnectionDetails<'_>,
            _: Option<()>,
        ) -> Result<Option<()>, Error> {
            assert_eq!(details.config.proxy().unwrap().host(), "caller-proxy");
            Err(Error::StatusCode(418))
        }
    }

    let config = ureq::Agent::config_builder()
        .proxy(Some(Proxy::new("http://caller-proxy:8080").unwrap()))
        .build();
    let agent = ureq::Agent::with_parts(config, CheckProxy, DefaultResolver::default());
    let url = Url::parse("https://example.test/font.ttf").unwrap();
    let err = FontFile::load_url_with_agent(url, &agent).err().unwrap();
    assert!(matches!(
        err.downcast_ref::<Error>(),
        Some(Error::StatusCode(418))
    ));
}

const LOCAL_FONT: &str = "assets/test/input/fonts/TestVariable.woff2";

fn local_font_config(dir: &std::path::Path, font: &std::path::Path) -> std::path::PathBuf {
    let config = dir.join("fonts.toml");
    let url = Url::from_file_path(font).unwrap();
    std::fs::write(
        &config,
        format!("[[fonts]]\nfamily = \"Fixture Mono\"\nfiles = [\"{url}\"]\n"),
    )
    .unwrap();
    config
}

fn embedded_font_bytes(svg: &str) -> Vec<u8> {
    let encoded = svg.split_once(";base64,").unwrap().1;
    let end = encoded
        .find(|ch: char| !ch.is_ascii_alphanumeric() && !"+/=".contains(ch))
        .unwrap();
    BASE64_STANDARD.decode(&encoded[..end]).unwrap()
}

#[test]
fn animation_embeds_one_face_with_glyphs_from_later_frames() {
    let dir = tempfile::tempdir().unwrap();
    let config = local_font_config(dir.path(), &repo_file(LOCAL_FONT));
    let cast = dir.path().join("glyphs.cast");
    std::fs::write(
        &cast,
        "{\"version\":2,\"width\":20,\"height\":5}\n[0,\"o\",\"A\"]\n[0.5,\"o\",\"Z\"]\n",
    )
    .unwrap();

    let render = |embed, subset| {
        Termframe::new([
            "--font-family",
            "Fixture Mono",
            "--embed-fonts",
            embed,
            "--subset-fonts",
            subset,
            "--config",
        ])
        .arg(&config)
        .arg("--cast")
        .arg(&cast)
        .stdout()
    };

    let linked = render("false", "true");
    assert!(linked.contains("file://"));
    assert!(!linked.contains("data:font/"));

    let full_svg = render("true", "false");
    let subset_svg = render("true", "true");
    for svg in [&full_svg, &subset_svg] {
        assert_eq!(svg.matches("@font-face").count(), 1);
        assert!(svg.contains("font-weight: 100 800"), "{svg}");
    }
    assert!(full_svg.contains("data:font/woff2;base64,"));
    assert!(subset_svg.contains("data:font/ttf;base64,"));
    let full = embedded_font_bytes(&full_svg);
    assert_eq!(full, std::fs::read(repo_file(LOCAL_FONT)).unwrap());
    let full_file = FontFile::load_bytes(&full, Location::from(LOCAL_FONT)).unwrap();
    assert!(full_file.font().unwrap().has_char('Q'));
    let subset = embedded_font_bytes(&subset_svg);
    let file = FontFile::load_bytes(&subset, Location::from("subset.ttf")).unwrap();
    let mut font = file.font().unwrap();
    assert!(font.has_char('A'));
    assert!(font.has_char('Z'));
    assert!(!font.has_char('Q'));
}

#[test]
fn invalid_font_does_not_truncate_animation_destination() {
    let dir = tempfile::tempdir().unwrap();
    let invalid = dir.path().join("invalid.ttf");
    std::fs::write(&invalid, b"invalid font data").unwrap();
    let config = local_font_config(dir.path(), &invalid);
    let destination = dir.path().join("output.svg");
    std::fs::write(&destination, b"existing output").unwrap();

    let error = Termframe::new(["--font-family", "Fixture Mono", "--config"])
        .arg(config)
        .arg("--cast")
        .arg(repo_file("assets/test/input/cast/basic.cast"))
        .arg("-o")
        .arg(&destination)
        .error();
    assert!(error.contains("failed to parse font"), "{error}");
    assert!(error.contains("invalid.ttf"), "{error}");
    assert_eq!(std::fs::read(destination).unwrap(), b"existing output");
}

#[test]
fn preparation_uses_primary_metrics_and_preserves_face_attributes() {
    use termframe::{config, font, render::FontWeight};

    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("weights.toml");
    std::fs::write(
        &config,
        r#"[font]
family = ["Primary Mono", "Fallback Mono"]
[[fonts]]
family = "Primary Mono"
files = ["TestBold.ttf", "TestMedium.ttf"]
[[fonts]]
family = "Fallback Mono"
files = ["TestItalicAxis.ttf"]
"#,
    )
    .unwrap();
    let settings = config::at(&[config]).no_default(true).load().unwrap();
    let options = font::prepare(&settings, "A", |file| {
        Ok(FontFile::load_file(
            repo_file("assets/test/input/fonts").join(file),
        )?)
    })
    .unwrap();

    assert!(
        options
            .faces
            .iter()
            .any(|face| face.weight == FontWeight::Bold)
    );
    assert!(
        options
            .faces
            .iter()
            .any(|face| face.weight == FontWeight::Fixed(500))
    );
    assert!(options.faces.iter().any(|face| face.style.is_none()));
    assert_eq!(options.metrics.width, 0.6);
    assert_eq!(options.metrics.ascender, 0.8);
    assert_eq!(options.metrics.descender, -0.2);
}

#[test]
fn test_font_location_to_url() {
    use termframe::font::Location;

    let location = Location::from("https://example.com/fonts/font.ttf");
    assert_eq!(
        location.to_url().unwrap().as_str(),
        "https://example.com/fonts/font.ttf"
    );

    let path = std::env::temp_dir().join("font.ttf");
    let location = Location::File(path.clone());
    assert_eq!(location.to_url().unwrap().to_file_path().unwrap(), path);

    let location = Location::from("fonts/font.ttf");
    let url = location.to_url().unwrap();
    assert_eq!(url.scheme(), "file");
    assert_eq!(
        url.to_file_path().unwrap(),
        std::env::current_dir().unwrap().join("fonts/font.ttf")
    );
}

#[test]
fn test_font_file_load_file_url() {
    use termframe::font::FontFile;
    use url::Url;

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("test font.woff2");
    let url = Url::from_file_path(&path).unwrap();
    assert!(url.as_str().contains("%20"));

    let err = FontFile::load_url(url.clone()).err().unwrap();
    let err = err.downcast_ref::<std::io::Error>().unwrap();
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);

    std::fs::copy(repo_file(LOCAL_FONT), path).unwrap();
    assert!(FontFile::load_url(url).is_ok());
}
