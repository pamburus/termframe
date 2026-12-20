//! The published SVG writer interface, shared across the compatibility baselines.

use std::rc::Rc;

use termframe::{
    config::{Settings, mode::Mode, winstyle::Window},
    render::{
        self, FontOptions,
        svg::{Options, SvgRenderer},
    },
    theme::Theme,
};
use termwiz::surface::Surface;

#[allow(dead_code)]
fn write_svg(
    settings: Rc<Settings>,
    font: FontOptions,
    theme: Rc<Theme>,
    window: Window,
    surface: &Surface,
    writer: &mut dyn std::io::Write,
) -> render::Result<()> {
    let options: render::Options = Options {
        settings,
        font,
        theme,
        window,
        title: Some("Compatibility fixture".into()),
        mode: Mode::Dark,
        background: None,
        foreground: None,
    };
    let renderer = SvgRenderer::new(options);
    renderer.render(surface, writer)?;
    render::Render::render(&renderer, surface, writer)
}
