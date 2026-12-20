use std::{borrow::Cow, collections::BTreeMap};

use askama::Template;
use csscolorparser::Color;
use termwiz::{
    cell::{CellAttributes, Intensity},
    color::{ColorAttribute, SrgbaTuple},
};

use super::Result;
use crate::render::Theme;

pub(super) struct PaletteBuilder<'a> {
    bg: Color,
    fg: Color,
    theme: &'a Theme,
    has_bg: bool,
    has_fg: bool,
    has_br_fg: bool,
    palette: BTreeMap<u8, Color>,
    var_palette: bool,
}

impl<'a> PaletteBuilder<'a> {
    /// Creates a new `PaletteBuilder`.
    ///
    /// # Arguments
    ///
    /// * `bg` - The background color.
    /// * `fg` - The foreground color.
    /// * `theme` - The theme to use.
    /// * `var_palette` - Whether to use a variable palette.
    pub(super) fn new(bg: Color, fg: Color, theme: &'a Theme, var_palette: bool) -> Self {
        Self {
            bg,
            fg,
            theme,
            has_bg: false,
            has_fg: false,
            has_br_fg: false,
            palette: BTreeMap::new(),
            var_palette,
        }
    }

    fn cell_foreground(&mut self, attrs: &CellAttributes, bold_is_bright: bool) -> ColorStyle {
        let color = attrs.foreground();
        if bold_is_bright && attrs.intensity() == Intensity::Bold {
            self.bright_fg(color)
        } else {
            self.fg(color)
        }
    }

    pub(super) fn text(&mut self, attrs: &CellAttributes, bold_is_bright: bool) -> ColorStyle {
        if attrs.reverse() {
            self.bg(attrs.background())
        } else {
            self.cell_foreground(attrs, bold_is_bright)
        }
    }

    pub(super) fn cell_background(
        &mut self,
        attrs: &CellAttributes,
        bold_is_bright: bool,
    ) -> Option<ColorStyle> {
        if attrs.reverse() {
            Some(self.cell_foreground(attrs, bold_is_bright))
        } else {
            let bg = attrs.background();
            if bg == ColorAttribute::Default {
                None
            } else {
                Some(self.bg(bg))
            }
        }
    }

    pub(super) fn underline(&self, attr: ColorAttribute) -> Option<Color> {
        if attr != ColorAttribute::Default
            && let Some(mut color) = self.theme.resolve(attr)
        {
            color.a = 1.0;
            Some(color)
        } else {
            None
        }
    }

    /// Resolves the background color style and adds it to the palette.
    ///
    /// # Arguments
    ///
    /// * `attr` - The color attribute.
    ///
    /// # Returns
    ///
    /// The resolved background color style.
    pub(super) fn bg(&mut self, attr: ColorAttribute) -> ColorStyle {
        match attr {
            ColorAttribute::Default => {
                if !self.var_palette {
                    return ColorStyle::Custom(self.bg);
                }
                self.has_bg = true;
                ColorStyleId::DefaultBackground.into()
            }
            ColorAttribute::PaletteIndex(i) => {
                let bg = self.bg;
                let color = || self.theme.resolve(attr).unwrap_or(bg);
                if !self.var_palette {
                    return ColorStyle::Custom(color());
                }
                self.palette.entry(i).or_insert_with(color);
                ColorStyleId::Palette(i).into()
            }
            ColorAttribute::TrueColorWithDefaultFallback(c)
            | ColorAttribute::TrueColorWithPaletteFallback(c, _) => Self::custom(c),
        }
    }

    /// Resolves the foreground color style and adds it to the palette.
    ///
    /// # Arguments
    ///
    /// * `attr` - The color attribute.
    ///
    /// # Returns
    ///
    /// The resolved foreground color style.
    pub(super) fn fg(&mut self, attr: ColorAttribute) -> ColorStyle {
        match attr {
            ColorAttribute::Default => {
                if !self.var_palette {
                    return ColorStyle::Custom(self.fg);
                }
                self.has_fg = true;
                ColorStyleId::DefaultForeground.into()
            }
            ColorAttribute::PaletteIndex(i) => {
                let fg = self.fg;
                let color = || self.theme.resolve(attr).unwrap_or(fg);
                if !self.var_palette {
                    return ColorStyle::Custom(color());
                }
                self.palette.entry(i).or_insert_with(color);
                ColorStyleId::Palette(i).into()
            }
            ColorAttribute::TrueColorWithDefaultFallback(c)
            | ColorAttribute::TrueColorWithPaletteFallback(c, _) => Self::custom(c),
        }
    }

    /// Resolves the bright foreground color style and adds it to the palette.
    ///
    /// # Arguments
    ///
    /// * `attr` - The color attribute.
    ///
    /// # Returns
    ///
    /// The resolved bright foreground color style.
    fn bright_fg(&mut self, attr: ColorAttribute) -> ColorStyle {
        let attr = match attr {
            ColorAttribute::Default => {
                if !self.var_palette {
                    return ColorStyle::Custom(*self.theme.bright_fg.as_ref().unwrap_or(&self.fg));
                }
                self.has_br_fg = true;
                return ColorStyleId::BrightForeground.into();
            }
            ColorAttribute::PaletteIndex(i) if i < 8 => ColorAttribute::PaletteIndex(i + 8),
            _ => attr,
        };
        self.fg(attr)
    }

    /// Generates a CSS template for the theme containing built palette colors.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the theme.
    ///
    /// # Returns
    ///
    /// The generated CSS template.
    pub(super) fn render(&self, scope: &str) -> Result<String> {
        let style = self.template(scope);
        if style.vars.is_empty() {
            Ok(String::new())
        } else {
            Ok(style.render()?)
        }
    }

    fn template(&self, name: &str) -> PaletteStyle {
        let mut vars = Vec::new();
        if self.has_bg {
            vars.push((
                ColorStyleId::DefaultBackground.name().into(),
                self.bg.to_css_hex().to_string(),
            ));
        }
        if self.has_fg {
            vars.push((
                ColorStyleId::DefaultForeground.name().into(),
                self.fg.to_css_hex().to_string(),
            ));
        }
        if self.has_br_fg {
            vars.push((
                ColorStyleId::BrightForeground.name().into(),
                self.theme
                    .bright_fg
                    .as_ref()
                    .unwrap_or(&self.fg)
                    .to_css_hex()
                    .to_string(),
            ));
        }
        for (i, color) in &self.palette {
            vars.push((
                ColorStyleId::Palette(*i).name().into(),
                color.to_css_hex().to_string(),
            ));
        }

        PaletteStyle {
            name: name.into(),
            vars,
        }
    }

    /// Creates a custom color style.
    ///
    /// # Arguments
    ///
    /// * `c` - The color tuple.
    ///
    /// # Returns
    ///
    /// The custom color style.
    fn custom(c: SrgbaTuple) -> ColorStyle {
        ColorStyle::Custom(Color::new(c.0, c.1, c.2, c.3))
    }
}

// ---

#[derive(Debug, Clone, PartialEq)]
pub(super) enum ColorStyle {
    Themed(ColorStyleId),
    Custom(Color),
}

impl ColorStyle {
    /// Renders the color style as a string.
    ///
    /// # Returns
    ///
    /// The rendered color style.
    fn render(&self) -> Cow<'static, str> {
        match self {
            ColorStyle::Themed(id) => format!("var({id})").into(),
            ColorStyle::Custom(color) => color.to_css_hex().to_string().into(),
        }
    }
}

impl PartialEq<ColorStyleId> for ColorStyle {
    fn eq(&self, id: &ColorStyleId) -> bool {
        match self {
            ColorStyle::Themed(i) => i == id,
            _ => false,
        }
    }
}

impl std::fmt::Display for ColorStyle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.render())
    }
}

impl From<ColorStyle> for svg::node::Value {
    fn from(style: ColorStyle) -> Self {
        style.render().as_ref().into()
    }
}

impl From<ColorStyleId> for ColorStyle {
    fn from(id: ColorStyleId) -> Self {
        ColorStyle::Themed(id)
    }
}

// ---

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ColorStyleId {
    DefaultBackground,
    DefaultForeground,
    BrightForeground,
    Palette(u8),
}

impl ColorStyleId {
    /// Returns the name of the color style ID.
    ///
    /// # Returns
    ///
    /// The name of the color style ID.
    fn name(&self) -> Cow<'static, str> {
        match self {
            ColorStyleId::DefaultBackground => "--bg".into(),
            ColorStyleId::DefaultForeground => "--fg".into(),
            ColorStyleId::BrightForeground => "--br-fg".into(),
            ColorStyleId::Palette(i) => format!("--c-{i}").into(),
        }
    }
}

impl std::fmt::Display for ColorStyleId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.name())
    }
}

#[derive(Template)]
#[template(path = "styles/theme.css")]
struct PaletteStyle {
    name: String,
    vars: Vec<(String, String)>,
}

#[cfg(test)]
mod tests;
