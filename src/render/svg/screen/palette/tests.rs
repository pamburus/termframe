use super::super::super::tests::Sample;
use super::*;
use crate::render::PaintOptions;
use crate::theme::Palette;

#[test]
fn test_palette_builder_bright_fg_without_var_palette() {
    let bg = Color::from_rgba8(255, 255, 255, 255);
    let fg = Color::from_rgba8(0, 0, 0, 255);
    let bright = Color::from_rgba8(0xaa, 0xbb, 0xcc, 255);

    let theme = |bright_fg| Theme {
        bg,
        fg,
        bright_fg,
        palette: Default::default(),
    };

    let bright_theme = theme(Some(bright));
    let default_theme = theme(None);
    let mut builder = PaletteBuilder::new(bg, fg, &bright_theme, false);
    assert_eq!(
        builder.bright_fg(ColorAttribute::Default),
        ColorStyle::Custom(bright)
    );

    let mut builder = PaletteBuilder::new(bg, fg, &default_theme, false);
    assert_eq!(
        builder.bright_fg(ColorAttribute::Default),
        ColorStyle::Custom(fg)
    );
}

#[test]
fn test_palette_builder_template_with_var_palette() {
    let bg = Color::from_rgba8(0x11, 0x11, 0x11, 255);
    let fg = Color::from_rgba8(0x22, 0x22, 0x22, 255);
    let bright = Color::from_rgba8(0x33, 0x33, 0x33, 255);
    let mut palette = Palette::default();
    palette[1] = Color::from_rgba8(0x44, 0x44, 0x44, 255);

    let theme = Theme {
        bg,
        fg,
        bright_fg: Some(bright),
        palette,
    };

    let mut builder = PaletteBuilder::new(bg, fg, &theme, true);
    builder.bg(ColorAttribute::Default);
    builder.fg(ColorAttribute::Default);
    builder.bright_fg(ColorAttribute::Default);
    builder.fg(ColorAttribute::PaletteIndex(1));

    let var = |id: ColorStyleId, hex: &str| (id.name().to_string(), hex.to_string());
    assert_eq!(
        builder.template("test").vars,
        vec![
            var(ColorStyleId::DefaultBackground, "#111111"),
            var(ColorStyleId::DefaultForeground, "#222222"),
            var(ColorStyleId::BrightForeground, "#333333"),
            var(ColorStyleId::Palette(1), "#444444"),
        ]
    );
}

#[test]
fn bright_foreground_resolves_already_bright_palette_entries() {
    let options = PaintOptions::sample();
    let mut palette = PaletteBuilder::new(options.theme.bg, options.theme.fg, &options.theme, true);
    assert_eq!(
        palette
            .bright_fg(ColorAttribute::PaletteIndex(9))
            .to_string(),
        "var(--c-9)"
    );
}
