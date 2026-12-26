//! Output format selection and compatibility with explicitly requested options.

use std::path::Path;

use clap::{ArgMatches, Command, ValueEnum, error::ErrorKind, parser::ValueSource};

use super::{ANIMATION_INPUT, id};

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    Svg,
    Png,
}

impl OutputFormat {
    pub(super) fn infer(filename: Option<&str>) -> Self {
        match filename.and_then(|name| Path::new(name).extension()) {
            Some(ext) if ext.eq_ignore_ascii_case("png") => Self::Png,
            _ => Self::Svg,
        }
    }

    pub(super) fn validate(
        self,
        matches: &ArgMatches,
        command: &mut Command,
    ) -> Result<(), clap::Error> {
        let explicit = |flag: &&str| matches.value_source(flag) == Some(ValueSource::CommandLine);
        let png_option = [id::SCALE, id::BASE_DPI].into_iter().find(explicit);
        let mut conflict = |message: String| command.error(ErrorKind::ArgumentConflict, message);
        if matches.contains_id(ANIMATION_INPUT) && (self == Self::Png || png_option.is_some()) {
            return Err(conflict(
                "animations require SVG output and cannot use PNG options".into(),
            ));
        }
        let (invalid, required) = match self {
            Self::Svg => (png_option, "PNG"),
            Self::Png => (
                [id::EMBED_FONTS, id::SUBSET_FONTS, id::VAR_PALETTE]
                    .into_iter()
                    .find(explicit),
                "SVG",
            ),
        };
        if let Some(flag) = invalid {
            return Err(conflict(format!("--{flag} requires {required} output")));
        }
        Ok(())
    }
}
