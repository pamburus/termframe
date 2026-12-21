//! Resolved appearance for the application workflows.

use std::rc::Rc;

use crate::{
    config::{mode::Mode, winstyle::Window},
    render::{DrawingOptions, FontOptions, PaintOptions},
    theme::Theme,
};

/// The resolved appearance shared by still screenshots and animation.
///
/// Both public paths refer to the same type.
///
/// ```
/// fn use_legacy_path(value: termframe::appearance::Appearance) -> termframe::animate::Appearance {
///     value
/// }
/// ```
pub struct Appearance {
    /// Layout and drawing choices.
    pub drawing: DrawingOptions,
    /// Resolved theme.
    pub theme: Rc<Theme>,
    /// Window style.
    pub window: Window,
    /// Appearance mode.
    pub mode: Mode,
}

impl Appearance {
    pub(crate) fn visible_title<'a>(&self, title: Option<&'a str>) -> Option<&'a str> {
        title.filter(|title| self.drawing.window.enabled && !title.is_empty())
    }

    /// Combines the shared appearance with the prepared fonts and workflow title.
    pub fn paint(self, font: FontOptions, title: Option<String>) -> PaintOptions {
        PaintOptions {
            drawing: self.drawing,
            theme: self.theme,
            window: self.window,
            mode: self.mode,
            font,
            title,
        }
    }
}
