use base64::prelude::*;
use harfrust::{Buffer, Font, ShapeOptions, ShaperFont};
use png::{ColorType, Decoder, OutputInfo};
use termframe::font::{FontFile, Location};
use tiny_skia::Pixmap;
use ttf_parser::{Face, GlyphId};
use url::Url;

use crate::support::termframe::{Termframe, has_line, repo_file};

#[test]
fn fonts_are_listed() {
    let output = Termframe::new(["--config", "-", "--list-fonts"]).stdout();
    assert!(has_line(&output, "JetBrains Mono"), "{output}");
}

#[test]
fn unconfigured_font_uses_generic_metrics() {
    let (svg, errors) = Termframe::new(["--mode", "dark", "--font-family", "Unconfigured Font"])
        .env("TERMFRAME_DEBUG_LOG", "warn")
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
    .env("TERMFRAME_DEBUG_LOG", "warn")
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
fn embedded_color_fonts_keep_emoji_and_ligatures() {
    for fixture in ["TestColor.woff2", "TestBitmap.ttf"] {
        let dir = tempfile::tempdir().unwrap();
        let config = local_font_config(
            dir.path(),
            &repo_file(format!("assets/test/input/fonts/{fixture}")),
        );
        let input = dir.path().join("input.txt");
        std::fs::write(&input, "😀👩‍💻❤️").unwrap();
        let svg = Termframe::new([
            "--embed-fonts",
            "true",
            "--subset-fonts",
            "true",
            "--font-family",
            "Fixture Mono",
            "--config",
        ])
        .arg(config)
        .stdin_file(input)
        .stdout();
        let bytes = embedded_font_bytes(&svg);
        let face = Face::parse(&bytes, 0).unwrap();
        assert!(face.glyph_index('🦊').is_none());
        assert!(
            face.raw_face()
                .table(ttf_parser::Tag::from_bytes(b"vmtx"))
                .is_none()
        );
        for text in ["😀", "👩‍💻", "❤️"] {
            let glyph = shaped_glyph(&bytes, text);
            if fixture.ends_with(".woff2") {
                assert!(face.is_color_glyph(glyph));
                assert!(face.color_palettes().is_some());
            } else {
                let image = face.glyph_raster_image(glyph, u16::MAX).unwrap();
                let original = include_bytes!("../../assets/test/input/fonts/TestBitmap.ttf");
                let source = Face::parse(original, 0).unwrap();
                let expected = source
                    .glyph_raster_image(shaped_glyph(original, text), u16::MAX)
                    .unwrap();
                assert_eq!(image.data, expected.data, "{text}");
            }
        }
    }
}

fn shaped_glyph(bytes: &[u8], text: &str) -> GlyphId {
    let font = Font::new(bytes.to_vec(), 0).unwrap();
    let instance = font.instance_builder().build();
    let shaper = ShaperFont::new(&instance);
    let mut buffer = Buffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    harfrust::shape(&shaper, &mut buffer, ShapeOptions::new()).unwrap();
    assert_eq!(buffer.glyph_infos().len(), 1, "{text}");
    let glyph = GlyphId(buffer.glyph_infos()[0].glyph_id.try_into().unwrap());
    assert_ne!(glyph.0, 0);
    glyph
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
    for existing in [false, true] {
        if existing {
            std::fs::write(&destination, b"existing output").unwrap();
        }

        let error = Termframe::new(["--font-family", "Fixture Mono", "--config"])
            .arg(&config)
            .arg("--cast")
            .arg(repo_file("assets/test/input/cast/basic.cast"))
            .arg("-o")
            .arg(&destination)
            .error();
        assert!(error.contains("failed to parse font"), "{error}");
        assert!(error.contains("invalid.ttf"), "{error}");
        if existing {
            assert_eq!(std::fs::read(&destination).unwrap(), b"existing output");
        } else {
            assert!(!destination.try_exists().unwrap());
        }
    }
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

#[cfg(target_os = "macos")]
#[test]
fn generic_family_discovers_installed_color_emoji() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("input.ansi");
    let output = dir.path().join("emoji.png");
    std::fs::write(&input, "🏹").unwrap();
    let (_, errors) = Termframe::new([
        "--window=false",
        "--background-opacity",
        "0",
        "--font-family",
        "monospace",
        "-W",
        "4",
        "-H",
        "1",
        "-o",
    ])
    .env("TERMFRAME_DEBUG_LOG", "warn")
    .arg(&output)
    .stdin_file(&input)
    .success();
    assert!(!errors.contains("font not found"), "{errors}");
    let image = Pixmap::decode_png(&std::fs::read(output).unwrap()).unwrap();
    assert!(
        image
            .pixels()
            .iter()
            .any(|pixel| { pixel.alpha() > 128 && pixel.red().abs_diff(pixel.blue()) > 50 })
    );
}

#[test]
fn png_renders_embedded_fonts_and_window() {
    use std::io::Cursor;

    let dir = tempfile::tempdir().unwrap();
    let config = local_font_config(dir.path(), &repo_file(LOCAL_FONT));
    let input = dir.path().join("input.ansi");
    let render = |text: &str, name: &str, options: &[&str]| {
        std::fs::write(&input, text).unwrap();
        let path = dir.path().join(name);
        let command = Termframe::new([
            "--mode",
            "dark",
            "--font-family",
            "Fixture Mono",
            "--config",
        ])
        .arg(&config)
        .arg("-W")
        .arg("12")
        .arg("-H")
        .arg("1")
        .arg("-o")
        .arg(&path)
        .stdin_file(&input);
        let stdout = options
            .iter()
            .fold(command, |command, arg| command.arg(arg))
            .stdout();
        assert!(stdout.is_empty());
        let bytes = std::fs::read(path).unwrap();
        let mut reader = Decoder::new(Cursor::new(bytes)).read_info().unwrap();
        let density = reader.info().pixel_dims.unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut pixels).unwrap();
        pixels.truncate(frame.buffer_size());
        if frame.color_type == ColorType::Rgba {
            assert!(pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[3] == 0));
        } else {
            panic!("window screenshot lost its transparent margins");
        }
        (pixels, density.xppu, frame)
    };

    let (empty, _, _) = render("", "empty.png", &["--scale", "2"]);
    let (regular, density, frame) = render("A", "screen.png", &["--scale", "1"]);
    let (scaled, scaled_density, scaled_frame) = render("A", "scaled.png", &[]);
    let (custom, custom_density, _) =
        render("A", "custom.png", &["--scale", "2", "--base-dpi", "96"]);
    let (decorated, _, _) = render("\x1b[4mA\x1b[0m", "decorated.png", &["--scale", "2"]);
    let (same_outline, _, _) = render(
        "Q",
        "same-outline.png",
        &["--scale", "2", "--base-dpi", "72"],
    );
    let (quadruple, quadruple_density, quadruple_frame) =
        render("A", "quadruple.png", &["--scale", "4"]);
    let (fractional, fractional_density, fractional_frame) =
        render("A", "fractional.png", &["--scale", "1.5"]);
    assert_eq!(density, 2835);
    assert_eq!(scaled_density, 5669);
    assert_eq!(custom_density, 7559);
    assert_eq!(quadruple_density, 11339);
    assert_eq!(fractional_density, 4252);
    for (scaled, ratio) in [
        (&scaled_frame, 2.0),
        (&quadruple_frame, 4.0),
        (&fractional_frame, 1.5),
    ] {
        for (base, pixels) in [(frame.width, scaled.width), (frame.height, scaled.height)] {
            // The one-times image already rounded its artwork size up to a pixel.
            assert!(f64::from(pixels) <= (f64::from(base) * ratio).ceil());
            assert!(f64::from(pixels) > (f64::from(base - 1) * ratio).ceil());
        }
    }
    // The opaque window geometry must scale with the output pixels.
    let bounds = |pixels: &[u8], frame: &OutputInfo| {
        let width = frame.width as usize;
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, pixel)| pixel[3] == 255)
            .fold(
                [width, frame.height as usize, 0, 0],
                |[left, top, right, bottom], (index, _)| {
                    let (x, y) = (index % width, index / width);
                    [left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1)]
                },
            )
    };
    let regular_bounds = bounds(&regular, &frame);
    assert!(regular_bounds[0] < regular_bounds[2] && regular_bounds[1] < regular_bounds[3]);
    for (pixels, frame, scale) in [
        (&scaled, &scaled_frame, 2.0),
        (&fractional, &fractional_frame, 1.5),
        (&quadruple, &quadruple_frame, 4.0),
    ] {
        for (baseline, actual) in regular_bounds.into_iter().zip(bounds(pixels, frame)) {
            assert!(
                (actual as f64 / scale - baseline as f64).abs() < 2.0,
                "opaque window bounds did not scale at {scale}×"
            );
        }
    }
    assert!(!regular.is_empty());
    assert!(empty != scaled, "configured font glyph did not appear");
    let added_underline = decorated
        .as_chunks::<4>()
        .0
        .iter()
        .zip(scaled.as_chunks::<4>().0)
        .enumerate()
        .filter(|(_, (after, before))| after != before)
        .map(|(index, _)| {
            (
                index % scaled_frame.width as usize,
                index / scaled_frame.width as usize,
            )
        })
        .collect::<Vec<_>>();
    assert!(added_underline.len() >= 4, "underline did not appear");
    assert!(added_underline.windows(4).any(|pixels| {
        pixels
            .windows(2)
            .all(|pair| pair[1] == (pair[0].0 + 1, pair[0].1))
    }));
    assert!(custom == scaled, "DPI changed the rendered pixels");
    assert!(
        same_outline == scaled,
        "PNG renderer did not use the embedded fixture font, whose A and Q have the same outline"
    );
}

#[test]
fn still_exports_load_a_configured_title_only_font() {
    let directory = tempfile::tempdir().unwrap();
    let config = local_font_config(directory.path(), &repo_file(LOCAL_FONT));
    let font = Url::from_file_path(repo_file(LOCAL_FONT)).unwrap();
    let fallback = directory.path().join("fallback.toml");
    std::fs::write(
        &fallback,
        format!(
            r#"[[fonts]]
family = "Title Primary"
files = []
fallback = {{ family = "Fixture Mono", files = ["{font}"] }}
"#
        ),
    )
    .unwrap();
    let style = directory.path().join("style.toml");
    let fallback_style = directory.path().join("fallback-style.toml");
    let macos = std::fs::read_to_string(repo_file("assets/window-styles/macos.toml")).unwrap();
    let macos = macos.replace("family = [", "family = [\n    \"Fixture Mono\",");
    std::fs::write(&style, &macos).unwrap();
    std::fs::write(
        &fallback_style,
        macos.replace("\"Fixture Mono\"", "\"Title Primary\""),
    )
    .unwrap();
    let input = directory.path().join("input.ansi");
    std::fs::write(&input, "").unwrap();

    let render = |title: &str, config: &std::path::Path, style: &std::path::Path| {
        let output = directory.path().join(format!("title-{title}.png"));
        Termframe::new(["--title", title, "--font-family", "sans-serif", "--config"])
            .arg(config)
            .arg("--window-style")
            .arg(style)
            .arg("-o")
            .arg(&output)
            .stdin_file(&input)
            .success();
        Pixmap::decode_png(&std::fs::read(output).unwrap()).unwrap()
    };
    // Q and Z share the same outline at every weight in TestVariable.
    let title = render("Z", &config, &style);
    assert_eq!(title.data(), render("Q", &fallback, &fallback_style).data());
    assert_ne!(title.data(), render("", &fallback, &fallback_style).data());

    let weight_config = local_font_config(
        directory.path(),
        &repo_file("assets/test/input/fonts/TestMedium.ttf"),
    );
    let render_weight = |weight: &str| {
        std::fs::write(
            &style,
            macos.replace(r#"weight = "bold""#, &format!("weight = {weight:?}")),
        )
        .unwrap();
        render("A", &weight_config, &style)
    };
    let bolder = render_weight("bolder");
    assert_eq!(bolder.data(), render_weight("700").data());
    assert_ne!(bolder.data(), render_weight("400").data());

    for weight in [Some("bold"), Some("lighter"), Some("500"), None] {
        let weight = weight.map_or_else(String::new, |value| format!("weight = {value:?}"));
        std::fs::write(
            &fallback_style,
            macos
                .replace("\"Fixture Mono\"", "\"Title Primary\"")
                .replace(r#"weight = "bold""#, &weight),
        )
        .unwrap();
        let (svg, _) = Termframe::new([
            "--title",
            "Q",
            "--embed-fonts",
            "--font-family",
            "sans-serif",
            "--config",
        ])
        .arg(&fallback)
        .arg("--window-style")
        .arg(&fallback_style)
        .stdin_file(&input)
        .success();
        assert!(svg.contains(r#"font-family="Title Primary, Fixture Mono,"#));
        assert!(svg.contains("font-family: Fixture Mono;"));
        assert!(svg.contains("data:font/"));
    }
}

#[test]
fn untitled_png_does_not_load_the_window_title_font() {
    let directory = tempfile::tempdir().unwrap();
    let config = local_font_config(directory.path(), &directory.path().join("missing.woff2"));
    let style = directory.path().join("style.toml");
    let macos = std::fs::read_to_string(repo_file("assets/window-styles/macos.toml")).unwrap();
    std::fs::write(
        &style,
        macos.replace("family = [", "family = [\n    \"Fixture Mono\","),
    )
    .unwrap();
    let input = directory.path().join("input.ansi");
    std::fs::write(&input, "").unwrap();
    let output = directory.path().join("untitled.png");

    Termframe::new(["--font-family", "sans-serif", "--config"])
        .arg(&config)
        .arg("--window-style")
        .arg(&style)
        .arg("-o")
        .arg(&output)
        .stdin_file(&input)
        .success();

    assert!(Pixmap::decode_png(&std::fs::read(output).unwrap()).is_ok());
}

#[test]
fn configured_fallback_files_are_shared_by_svg_and_png() {
    let directory = tempfile::tempdir().unwrap();
    let config = directory.path().join("config.toml");
    let configure = |family: &str| {
        std::fs::write(
            &config,
            format!(
                r#"[font]
family = ["Primary", "monospace"]
[[fonts]]
family = "Primary"
files = []
fallback = {{ family = {family:?}, files = [{font:?}] }}
"#,
                font = repo_file(LOCAL_FONT).to_str().unwrap(),
            ),
        )
        .unwrap()
    };

    configure("Fixture, Mono");

    let input = directory.path().join("input.ansi");
    let render = |text: &str, extension: &str| {
        std::fs::write(&input, text).unwrap();
        let output = directory.path().join(format!("{text}.{extension}"));
        Termframe::new(["-W", "12", "-H", "1", "--config"])
            .arg(&config)
            .arg("-o")
            .arg(&output)
            .stdin_file(&input)
            .success();
        std::fs::read(output).unwrap()
    };
    let svg = String::from_utf8(render("A", "svg")).unwrap();
    assert!(svg.contains(r#"font-family="Primary, &apos;Fixture, Mono&apos;, monospace""#));
    assert!(svg.contains("font-family: 'Fixture, Mono';"));
    let comma_family = render("A", "png");
    assert_eq!(comma_family, render("Q", "png"));
    configure("Fixture Mono");
    let plain_family = render("A", "png");
    assert_ne!(plain_family, render(" ", "png"));
    assert_eq!(comma_family, plain_family);
}

#[test]
fn svg_layout_settings_do_not_change_png() {
    let directory = tempfile::tempdir().unwrap();
    let config = directory.path().join("config.toml");
    let input = directory.path().join("input.ansi");
    std::fs::write(&input, "\x1b[41m  \x1b[44m  \x1b[0m╭─").unwrap();
    let render = |precision: u8, stroke: f32, extension: &str| {
        std::fs::write(
            &config,
            format!("[rendering.svg]\nprecision = {precision}\nstroke = {stroke}\n"),
        )
        .unwrap();
        let output = directory.path().join(format!("output.{extension}"));
        Termframe::new(["--mode", "dark", "--window=false", "--config"])
            .arg(&config)
            .arg("-W")
            .arg("12")
            .arg("-H")
            .arg("1")
            .arg("-o")
            .arg(&output)
            .stdin_file(&input)
            .success();
        std::fs::read(output).unwrap()
    };
    let svg = |precision, stroke| String::from_utf8(render(precision, stroke, "svg")).unwrap();
    let root = |svg: String| svg.lines().next().unwrap().to_owned();
    let default_svg = svg(3, 0.025);
    assert_ne!(root(svg(0, 0.025)), root(default_svg.clone()));
    assert!(default_svg.contains(r#"stroke-width="0.025""#));
    assert!(svg(3, 0.25).contains(r#"stroke-width="0.25""#));

    let default_png = render(3, 0.025, "png");
    assert_eq!(render(0, 0.025, "png"), default_png);
    assert_eq!(render(3, 0.25, "png"), default_png);
    let pixels = Pixmap::decode_png(&default_png).unwrap();
    // At 2× the first colored cell starts at x=19.2. The stroke
    // reaches x=18, where the fill alone would leave the background.
    assert_ne!(pixels.pixel(18, 20).unwrap(), pixels.pixel(0, 20).unwrap());
}

#[test]
fn title_faces_leave_generic_terminal_metrics_intact() {
    use termframe::{config, font};

    let directory = tempfile::tempdir().unwrap();
    let config = local_font_config(directory.path(), &repo_file(LOCAL_FONT));
    let settings = config::at(&[config]).no_default(true).load().unwrap();
    let title_families = ["Fixture Mono".into()];
    let load = |file: &str| Ok(FontFile::load(Location::from(file))?);
    let plain = font::prepare_for_svg(&settings, "iWiW", None, &title_families, load).unwrap();
    let titled = font::prepare_for_svg(
        &settings,
        "iWiW",
        Some(font::TitleLayout {
            text: "A",
            fit: &|text, _, _| text.to_owned(),
        }),
        &title_families,
        load,
    )
    .unwrap();
    let face = FontFile::load_file(repo_file(LOCAL_FONT)).unwrap();
    assert_ne!(face.font().unwrap().ascender(), plain.metrics.ascender);
    assert!(plain.faces.is_empty());
    assert_eq!(titled.faces.len(), 1);
    assert_eq!(titled.metrics.width, plain.metrics.width);
    assert_eq!(titled.metrics.ascender, plain.metrics.ascender);
    assert_eq!(titled.metrics.descender, plain.metrics.descender);
}

#[test]
fn animated_svg_does_not_load_additional_still_fonts() {
    let directory = tempfile::tempdir().unwrap();
    let config = local_font_config(directory.path(), &directory.path().join("missing.woff2"));
    let mut settings = std::fs::read_to_string(&config).unwrap();
    settings.push_str(&format!(
        r#"
[[fonts]]
family = "Animation Screen"
files = ["{}"]
fallback = {{ family = "Missing Fallback", files = ["{}"] }}
"#,
        Url::from_file_path(repo_file(LOCAL_FONT)).unwrap(),
        Url::from_file_path(directory.path().join("missing-fallback.woff2")).unwrap(),
    ));
    std::fs::write(&config, settings).unwrap();
    let style = directory.path().join("style.toml");
    let macos = std::fs::read_to_string(repo_file("assets/window-styles/macos.toml")).unwrap();
    std::fs::write(
        &style,
        macos.replace("family = [", "family = [\n    \"Fixture Mono\","),
    )
    .unwrap();
    let recording = directory.path().join("demo.cast");
    let cast = std::fs::read_to_string(repo_file("assets/test/input/cast/basic.cast")).unwrap();
    std::fs::write(&recording, cast.replace(r#""width":20"#, r#""width":60"#)).unwrap();

    let svg = Termframe::new(["--font-family", "Animation Screen", "--config"])
        .arg(&config)
        .arg("--window-style")
        .arg(&style)
        .arg("--cast")
        .arg(&recording)
        .stdout();

    assert!(svg.contains("@keyframes"));
    assert!(svg.contains(">demo.cast</text>"), "{svg}");
}

#[test]
fn png_warns_once_for_each_missing_terminal_or_title_glyph() {
    let dir = tempfile::tempdir().unwrap();
    let config = local_font_config(dir.path(), &repo_file(LOCAL_FONT));
    let style = dir.path().join("style.toml");
    let macos = std::fs::read_to_string(repo_file("assets/window-styles/macos.toml")).unwrap();
    let (before, families) = macos.split_once("family = [").unwrap();
    let (_, after) = families.split_once(']').unwrap();
    let macos = format!(r#"{before}family = ["Fixture Mono"]{after}"#);
    std::fs::write(&style, macos).unwrap();
    let input = dir.path().join("missing.ansi");
    std::fs::write(&input, "A\u{e000}\u{e000}").unwrap();
    let output = dir.path().join("missing.png");
    let (_, stderr) = Termframe::new([
        "--title",
        "A\u{e001}",
        "--font-family",
        "Fixture Mono",
        "--config",
    ])
    .env("TERMFRAME_DEBUG_LOG", "warn")
    .arg(config)
    .arg("--window-style")
    .arg(style)
    .arg("-o")
    .arg(&output)
    .stdin_file(input)
    .success();

    let warnings: Vec<_> = stderr
        .lines()
        .filter(|line| line.contains("font not found for character"))
        .collect();
    assert_eq!(warnings.len(), 2, "{stderr}");
    for missing in ['\u{e000}', '\u{e001}'] {
        assert!(
            warnings.iter().any(|warning| warning.contains(missing)),
            "{stderr}"
        );
    }
}

#[test]
fn animated_svg_embeds_fonts_only_when_used_by_terminal_text() {
    let dir = tempfile::tempdir().unwrap();
    let config = local_font_config(dir.path(), &repo_file(LOCAL_FONT));
    let style = dir.path().join("style.toml");
    let macos = std::fs::read_to_string(repo_file("assets/window-styles/macos.toml")).unwrap();
    std::fs::write(
        &style,
        macos.replace("family = [", "family = [\n    \"Fixture Mono\","),
    )
    .unwrap();
    let input = dir.path().join("title.cast");
    let render = |text: &str| {
        std::fs::write(
            &input,
            format!("{{\"version\":2,\"width\":80,\"height\":5}}\n[0,\"o\",{text:?}]\n"),
        )
        .unwrap();
        Termframe::new([
            "--title",
            "QWXYZ",
            "--font-family",
            "Fixture Mono",
            "--embed-fonts",
            "true",
            "--subset-fonts",
            "true",
            "--config",
        ])
        .arg(&config)
        .arg("--window-style")
        .arg(&style)
        .arg("--cast")
        .arg(&input)
        .stdout()
    };
    let title_only = render(" ");
    assert!(title_only.contains(">QWXYZ</text>"), "{title_only}");
    assert!(
        !title_only.contains("font-family: Fixture Mono;"),
        "{title_only}"
    );
    assert!(render("A").contains("font-family: Fixture Mono;"));
}

#[test]
fn svg_font_family_trimming_respects_configuration_in_stills_and_animations() {
    let fixture = std::fs::read(repo_file("assets/test/input/fonts/FixtureText.woff2")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("fonts.toml");
    let input = dir.path().join("text");
    std::fs::write(&input, "hello").unwrap();
    for (trim, expected) in [
        (true, "FixtureText, monospace"),
        (
            false,
            "FixtureText, FixtureIcons, FixtureBraille, monospace",
        ),
    ] {
        std::fs::write(
            &config,
            format!(
                r#"
[font]
family = ["FixtureText", "FixtureIcons", "FixtureBraille", "monospace"]
[rendering.svg]
embed-fonts = true
trim-font-families = {trim}
"#
            ),
        )
        .unwrap();
        let command =
            || Termframe::new(["--mode", "dark", "--window=false", "--config"]).arg(&config);
        let still = command().stdin_file(&input).stdout();
        let animation = command()
            .arg("--cast")
            .arg(repo_file("assets/test/input/cast/basic.cast"))
            .arg("-o")
            .arg("-")
            .stdout();
        for svg in [still, animation] {
            let families = svg
                .split("font-family=\"")
                .skip(1)
                .map(|s| s.split('"').next().unwrap())
                .collect::<Vec<_>>();
            assert!(!families.is_empty());
            for family in families {
                assert_eq!(family, expected);
            }
            assert_eq!(svg.matches("@font-face").count(), 1);
            assert!(svg.contains("font-family: FixtureText;"));
            assert_eq!(embedded_font_bytes(&svg), fixture);
        }
    }
}

#[test]
fn split_faces_use_each_frames_text_and_emit_only_matching_ranges() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("split.toml");
    let font = Url::from_file_path(repo_file(LOCAL_FONT)).unwrap();
    std::fs::write(
        &config,
        format!(
            r#"
[[fonts]]
family = "Split"
files = [
    {{ source = "{font}", unicode-range = "U+41" }},
    {{ source = "{font}", unicode-range = "U+41, U+51" }},
    {{ source = "missing.ttf", unicode-range = "U+1F600-1F64F" }},
]
"#
        ),
    )
    .unwrap();
    let cast = dir.path().join("split.cast");
    std::fs::write(
        &cast,
        r#"{"version":2,"width":20,"height":5}
[0.0,"o","A"]
[0.5,"o","\rQ"]
"#,
    )
    .unwrap();
    let svg = Termframe::new([
        "--font-family",
        "Split",
        "--embed-fonts",
        "true",
        "--subset-fonts",
        "true",
        "--config",
    ])
    .arg(config)
    .arg("--cast")
    .arg(cast)
    .stdout();
    assert_eq!(svg.matches("@font-face").count(), 2);
    assert!(svg.contains("unicode-range: U+41;"));
    assert!(svg.contains("unicode-range: U+41, U+51;"));
}

#[test]
fn split_files_respect_title_and_screen_stacks_and_actual_coverage() {
    use termframe::{config, font};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ranges.toml");
    std::fs::write(
        &path,
        r#"
[font]
family = ["Screen"]
[[fonts]]
family = "Screen"
files = [
    { source = "TestVariable.woff2", unicode-range = "U+41, U+10FFFF" },
    { source = "missing.ttf", unicode-range = "U+51" },
    "TestRegular.woff2",
]
[[fonts]]
family = "Window"
files = []
fallback = { family = "Title", files = [
    { source = "TestVariable.woff2", unicode-range = "U+51" },
    { source = "missing.ttf", unicode-range = "U+41" },
] }
"#,
    )
    .unwrap();
    let settings = config::at(&[path]).no_default(true).load().unwrap();
    let options = font::prepare_for_svg(
        &settings,
        "A\u{10ffff}",
        Some(font::TitleLayout {
            text: "Q",
            fit: &|text, _, _| text.to_owned(),
        }),
        &["Window".into(), "Title".into()],
        |file| {
            Ok(FontFile::load_file(
                repo_file("assets/test/input/fonts").join(file),
            )?)
        },
    )
    .unwrap();
    let [title, plain, screen] = options.faces.as_slice() else {
        panic!("unexpected faces")
    };
    assert!(plain.unicode_range.is_none());
    assert!(screen.chars.has_char('A'));
    assert!(!screen.chars.has_char('Q'));
    assert!(!screen.chars.has_char(char::MAX));
    assert!(title.chars.has_char('Q'));
    assert!(!title.chars.has_char('A'));
}

#[test]
fn only_a_clipped_title_requests_the_ellipsis_file() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("title.toml");
    std::fs::write(
        &config,
        r#"[[fonts]]
family = "Split Title"
files = [
    { source = "missing-ellipsis.ttf", unicode-range = "U+2026" },
    { source = "missing-suffix.ttf", unicode-range = "U+51" },
]
"#,
    )
    .unwrap();
    let style = dir.path().join("style.toml");
    let macos = std::fs::read_to_string(repo_file("assets/window-styles/macos.toml")).unwrap();
    std::fs::write(
        &style,
        macos.replace("family = [", "family = [\"Split Title\", "),
    )
    .unwrap();
    let input = dir.path().join("empty.txt");
    std::fs::write(&input, "").unwrap();
    let render = |title: &str| {
        Termframe::new(["--width", "80", "--title", title, "--config"])
            .arg(&config)
            .arg("--window-style")
            .arg(&style)
            .stdin_file(&input)
    };
    assert!(render("A").stdout().contains(">A</text>"));
    let clipped = format!("{}Q", "A".repeat(200));
    let error = render(&clipped).error();
    assert!(error.contains("missing-ellipsis.ttf"), "{error}");
    std::fs::write(
        &config,
        format!(
            r#"[[fonts]]
family = "Split Title"
files = [
    {{ source = "{}", unicode-range = "U+2026" }},
    {{ source = "missing-suffix.ttf", unicode-range = "U+51" }},
]
"#,
            Url::from_file_path(repo_file(LOCAL_FONT)).unwrap()
        ),
    )
    .unwrap();
    assert!(render(&clipped).stdout().contains("…</text>"));
}
