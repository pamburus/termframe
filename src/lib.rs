// std imports

// third-party imports
use csscolorparser::Color;
use termwiz::color::SrgbaTuple;

// Public exports
pub mod app;
pub use app::animate;
pub mod animation;
pub mod appdirs;
pub mod appearance;
pub mod cast;
pub mod cli;
pub mod command;
pub mod config;
pub mod diagnostics;
pub mod error;
pub mod font;
pub mod fontformat;
pub mod help;
pub mod output;
pub mod render;
pub mod syntax;
pub mod term;
pub mod theme;
pub mod ureqmw;
pub mod xerr;

// test utilities
#[cfg(test)]
pub(crate) mod testing;

// Re-export key types needed for tests
pub use config::Source;

/// Trait for converting between types
pub trait Convert<T> {
    fn convert(&self) -> T;
}

impl Convert<font::FontWeight> for config::FontWeight {
    fn convert(&self) -> font::FontWeight {
        match self {
            config::FontWeight::Normal => font::FontWeight::Normal,
            config::FontWeight::Bold => font::FontWeight::Bold,
            config::FontWeight::Fixed(weight) => font::FontWeight::Fixed(*weight),
        }
    }
}

impl Convert<font::FontWeights> for config::FontWeights {
    fn convert(&self) -> font::FontWeights {
        font::FontWeights {
            normal: self.normal.convert(),
            bold: self.bold.convert(),
            faint: self.faint.convert(),
        }
    }
}

impl Convert<SrgbaTuple> for Color {
    fn convert(&self) -> SrgbaTuple {
        let x = self.to_rgba8();
        (x[0], x[1], x[2], x[3]).into()
    }
}

impl Convert<Color> for SrgbaTuple {
    fn convert(&self) -> Color {
        self.as_rgba_u8().into()
    }
}
