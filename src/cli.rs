// std imports
use std::{fmt, str::FromStr, time::Duration};

// third-party imports
use clap::{
    Args, Parser, ValueEnum,
    builder::{Styles, styling::AnsiColor},
    value_parser,
};
use clap_complete::Shell;
use enumset_ext::convert::str::EnumSet;

// local imports
use crate::{
    animate::{self, Input, Source},
    cast, command,
    config::{
        self, DimensionWithInitial, FontFamilyOption, PaddingOption, Settings, ThemeSetting,
        animation::{Crossfade, Fps, MaxIdle},
    },
    error::{UsageRequest, UsageResponse},
    output::Output,
};

const ANIMATION_OPTIONS: &str = "Animation Options";
const ANIMATION_INPUT: &str = "animation_input";

const STYLES: Styles = Styles::styled()
    .header(AnsiColor::Green.on_default().bold())
    .usage(AnsiColor::Green.on_default().bold())
    .literal(AnsiColor::Cyan.on_default().bold())
    .placeholder(AnsiColor::Cyan.on_default())
    .valid(AnsiColor::Green.on_default())
    .invalid(AnsiColor::Yellow.on_default())
    .context(AnsiColor::Cyan.on_default().dimmed())
    .context_value(AnsiColor::Cyan.on_default());

/// Terminal output SVG screenshot tool.
#[derive(Parser)]
#[command(version, styles = STYLES, disable_help_flag = true)]
pub struct Opt {
    #[command(flatten)]
    pub bootstrap: BootstrapArgs,

    /// Terminal width: N|auto|MIN..MAX[:STEP][@INIT].
    #[arg(long, short = 'W', default_value_t = cfg().terminal.width, overrides_with = "width", value_name = "COLUMNS")]
    pub width: DimensionWithInitial<u16>,

    /// Terminal height: N|auto|MIN..MAX[:STEP][@INIT].
    #[arg(long, short = 'H', default_value_t = cfg().terminal.height, overrides_with = "height", value_name = "LINES")]
    pub height: DimensionWithInitial<u16>,

    /// Override padding for the inner text in font size units.
    #[arg(long, overrides_with = "padding", value_name = "EM")]
    pub padding: Option<f32>,

    /// Font family.
    ///
    /// Multiple comma separated values can be provided.
    #[arg(long, value_parser = trim, num_args = 1.., value_delimiter = ',', overrides_with = "font_family", value_name = "NAME")]
    pub font_family: Vec<String>,

    /// Font size.
    #[arg(long, default_value_t = cfg().font.size.into(), overrides_with = "font_size", value_name = "SIZE")]
    pub font_size: f32,

    /// Normal font weight.
    #[arg(long, default_value_t = cfg().font.weights.normal.into(), overrides_with = "font_weight", value_name = "WEIGHT")]
    pub font_weight: FontWeight,

    /// Embed fonts.
    ///
    /// Embeds the font files into the SVG output if possible.
    ///
    /// Note: make sure the font license allows this type of redistribution.
    #[arg(
        long,
        num_args = 0..=1,
        default_value_t = cfg().rendering.svg.embed_fonts,
        default_missing_value = "true",
        hide_possible_values = true,
        overrides_with = "embed_fonts",
        value_name = "ENABLED",
    )]
    pub embed_fonts: bool,

    /// Subset fonts.
    ///
    /// Subsetting fonts can significantly reduce the output SVG size, especially when using large font files with many glyphs.
    ///
    /// Experimental, known to have compatibility issues.
    #[arg(
        long,
        num_args = 0..=1,
        default_value_t = cfg().rendering.svg.subset_fonts,
        default_missing_value = "true",
        hide_possible_values = true,
        overrides_with = "subset_fonts",
        value_name = "ENABLED",
    )]
    pub subset_fonts: bool,

    /// Bright bold text.
    ///
    /// Use bright colors for bold text.
    #[arg(
        long,
        num_args = 0..=1,
        default_value_t = cfg().rendering.bold_is_bright,
        default_missing_value = "true",
        hide_possible_values = true,
        overrides_with = "bold_is_bright",
        value_name = "ENABLED",
    )]
    pub bold_is_bright: bool,

    /// Draw block elements and box-drawing characters as shapes instead of using font glyphs.
    #[arg(
        long,
        num_args = 0..=1,
        default_value_t = cfg().rendering.builtin_glyphs,
        default_missing_value = "true",
        hide_possible_values = true,
        overrides_with = "builtin_glyphs",
        value_name = "ENABLED",
    )]
    pub builtin_glyphs: bool,

    /// Bold text font weight.
    #[arg(long, default_value_t = cfg().font.weights.bold.into(), overrides_with = "bold_font_weight", value_name = "WEIGHT")]
    pub bold_font_weight: FontWeight,

    /// Faint text opacity.
    #[arg(long, default_value_t = cfg().rendering.faint_opacity.into(), overrides_with = "faint_opacity", value_name = "0..1")]
    pub faint_opacity: f32,

    /// Faint text font weight.
    #[arg(long, default_value_t = cfg().font.weights.faint.into(), overrides_with = "faint_font_weight", value_name = "WEIGHT")]
    pub faint_font_weight: FontWeight,

    /// Line height, factor of the font size.
    #[arg(long, default_value_t = cfg().rendering.line_height.into(), overrides_with = "line_height", value_name = "FACTOR")]
    pub line_height: f32,

    /// Appearance.
    ///
    /// Override dark or light mode.
    #[arg(long, value_enum, default_value_t = cfg().mode, overrides_with = "mode")]
    pub mode: config::mode::ModeSetting,

    /// Color theme.
    #[arg(long, default_value_t = cfg().theme.clone().normalized(), overrides_with = "theme")]
    pub theme: ThemeSetting,

    /// Default background opacity.
    ///
    /// Use 0 for a transparent background.
    /// Cells with an explicit background color stay opaque.
    #[arg(long, default_value_t = cfg().rendering.background_opacity.into(), overrides_with = "background_opacity", value_name = "0..1")]
    pub background_opacity: f32,

    /// Enable window.
    #[arg(long,
        num_args = 0..=1,
        default_value_t = cfg().window.enabled,
        default_missing_value = "true",
        hide_possible_values = true,
        overrides_with = "window",
        value_name = "ENABLED",
    )]
    pub window: bool,

    /// Enable window shadow.
    #[arg(
        long,
        num_args = 0..=1,
        default_value_t = cfg().window.shadow,
        default_missing_value = "true",
        hide_possible_values = true,
        overrides_with = "window_shadow",
        value_name = "ENABLED",
    )]
    pub window_shadow: bool,

    /// Override window margin.
    #[arg(long, overrides_with = "window_margin", value_name = "PIXELS")]
    pub window_margin: Option<f32>,

    /// Window style.
    #[arg(long, overrides_with = "window_style", value_name = "NAME")]
    pub window_style: Option<String>,

    /// Window title.
    #[arg(long, overrides_with = "title", value_name = "TITLE")]
    pub title: Option<String>,

    /// Show command.
    ///
    /// Show the executed command in the terminal output.
    #[arg(
        long,
        num_args = 0..=1,
        default_value_t = cfg().command.show,
        default_missing_value = "true",
        hide_possible_values = true,
        overrides_with = "show_command",
        value_name = "ENABLED"
    )]
    pub show_command: bool,

    /// Command prompt to show before the executed command.
    #[arg(
        long,
        default_value_t = cfg().command.prompt.clone(),
        overrides_with = "command_prompt",
        value_name = "PROMPT"
    )]
    pub command_prompt: String,

    /// Syntax theme.
    ///
    /// When set, the command is highlighted.
    /// Use --list-syntax-themes to see available themes.
    #[arg(long, default_values = cfg().syntax.theme.clone().map(|t| t.normalized().to_string()), overrides_with = "syntax_theme", value_name = "THEME")]
    pub syntax_theme: Option<ThemeSetting>,

    /// Build CSS palette.
    ///
    /// Build palette using CSS variables for basic ANSI colors.
    #[arg(
        long,
        num_args = 0..=1,
        default_value_t = cfg().rendering.svg.var_palette,
        default_missing_value = "true",
        hide_possible_values = true,
        overrides_with = "var_palette",
        value_name = "ENABLED",
    )]
    pub var_palette: bool,

    /// Output file.
    ///
    /// Use '-' for stdout.
    #[arg(long, short = 'o', overrides_with = "output", value_name = "FILE")]
    pub output: Option<String>,

    /// Render asciicast v2 or v3 as SVG (use '-' for stdin).
    #[arg(
        long,
        value_name = "FILE",
        help_heading = ANIMATION_OPTIONS,
        group = ANIMATION_INPUT,
        conflicts_with_all = ["command", "args", "width", "height", "timeout", "show_command", "command_prompt"]
    )]
    pub cast: Option<String>,

    /// Record with asciinema and render an SVG on exit.
    #[arg(
        long,
        help_heading = ANIMATION_OPTIONS,
        group = ANIMATION_INPUT,
        conflicts_with_all = ["width", "height", "timeout", "show_command", "command_prompt"]
    )]
    pub record: bool,

    /// Sample the terminal at this many frames per second.
    #[arg(long_help = format!(
        "Sample the terminal at this many frames per second.\n\n\
         Consecutive identical screens share a frame. Maximum: {}.",
        Fps::MAX
    ))]
    #[arg(long, default_value_t = cfg().animation.fps, overrides_with = "fps", value_name = "FPS", help_heading = ANIMATION_OPTIONS, requires = ANIMATION_INPUT)]
    pub fps: Fps,

    /// Crossfade by a fraction of a frame (0 to 1).
    #[arg(long, default_value_t = cfg().animation.crossfade, overrides_with = "crossfade", value_name = "FRACTION", help_heading = ANIMATION_OPTIONS, requires = ANIMATION_INPUT)]
    pub crossfade: Crossfade,

    /// Cap playback pauses, and hold the final screen this long.
    #[arg(long, default_value_t = cfg().animation.max_idle, overrides_with = "max_idle", value_name = "SECONDS", help_heading = ANIMATION_OPTIONS, requires = ANIMATION_INPUT)]
    pub max_idle: MaxIdle,

    /// Start playback at this recording timestamp.
    ///
    /// Earlier output is replayed to reconstruct the starting screen.
    #[arg(long, default_value = "0", value_name = "SECONDS", help_heading = ANIMATION_OPTIONS, requires = ANIMATION_INPUT, value_parser = parse_start_at)]
    pub start_at: f64,

    /// Command timeout.
    #[arg(
        long,
        overrides_with = "timeout",
        default_value_t = 5,
        value_name = "SECONDS"
    )]
    pub timeout: u64,

    /// List themes.
    ///
    /// Print available themes optionally filtered by tags and exit.
    #[arg(
        long,
        num_args=0..=1,
        value_name = "TAGS",
        require_equals = true,
        value_parser = ThemeTagSet::clap_parser(),
    )]
    pub list_themes: Option<Option<ThemeTagSet>>,

    /// List syntax highlighting themes.
    ///
    /// Print available syntax highlighting themes and exit.
    #[arg(
        long,
        num_args=0..=1,
        value_name = "TAGS",
        require_equals = true,
        value_parser = ThemeTagSet::clap_parser(),
    )]
    pub list_syntax_themes: Option<Option<ThemeTagSet>>,

    /// List window styles.
    ///
    /// Print available window styles and exit.
    #[arg(long)]
    pub list_window_styles: bool,

    /// List fonts.
    ///
    /// Print configured fonts and exit, any font not listed here cannot be embedded and may not be properly rendered.
    #[arg(long)]
    pub list_fonts: bool,

    /// Print help.
    #[arg(
        long,
        num_args=0..=1,
        value_name = "VERBOSITY",
        default_missing_value = "short",
        require_equals = true,
    )]
    pub help: Option<HelpVerbosity>,

    /// Completions.
    ///
    /// Print shell auto-completion script and exit.
    #[arg(long, value_parser = value_parser!(Shell), value_name = "SHELL")]
    pub shell_completions: Option<Shell>,

    /// Print man page and exit.
    #[arg(long)]
    pub man_page: bool,

    /// Command to run.
    pub command: Option<String>,

    /// Arguments provided to the command.
    #[arg(trailing_var_arg(true))]
    pub args: Vec<String>,
}

impl Opt {
    /// Returns where the SVG is written.
    pub fn output(&self) -> Output {
        match self.output.as_deref() {
            None | Some("" | STDIO) => Output::Stdout,
            Some(path) => Output::File(path.into()),
        }
    }

    /// Returns the animation request, if a recording is to be animated.
    pub fn animation(&self) -> Option<animate::Request> {
        let mut title = self.title.clone();
        let source = if let Some(cast) = &self.cast {
            Source::Cast(if cast == STDIO {
                Input::Stdin
            } else {
                Input::File(cast.into())
            })
        } else if self.record {
            title = title.or_else(|| command::to_title(self.command.as_deref(), &self.args));
            Source::Record {
                command: self
                    .command
                    .as_deref()
                    .map(|program| cast::encode_command(program, &self.args)),
            }
        } else {
            return None;
        };
        Some(animate::Request {
            source,
            output: self.output(),
            title,
            start_at: self.start_at,
        })
    }
}

impl config::Patch for Opt {
    /// Applies the options from the command line arguments to the given settings.
    ///
    /// # Arguments
    ///
    /// * `settings` - The current settings to be patched.
    ///
    /// # Returns
    ///
    /// The patched settings.
    fn patch(&self, settings: Settings) -> Settings {
        let mut settings = settings;

        if !self.font_family.is_empty() {
            settings.font.family = FontFamilyOption::Multiple(self.font_family.clone());
        }
        settings.font.size = self.font_size.into();
        settings.font.weights.normal = self.font_weight.into();
        settings.font.weights.bold = self.bold_font_weight.into();
        settings.font.weights.faint = self.faint_font_weight.into();
        settings.rendering.svg.embed_fonts = self.embed_fonts;
        settings.rendering.svg.subset_fonts = self.subset_fonts;
        settings.rendering.svg.var_palette = self.var_palette;
        settings.rendering.faint_opacity = self.faint_opacity.into();
        settings.rendering.background_opacity = self.background_opacity.into();
        settings.rendering.line_height = self.line_height.into();
        settings.rendering.bold_is_bright = self.bold_is_bright;
        settings.rendering.builtin_glyphs = self.builtin_glyphs;
        settings.theme = self.theme.clone();
        if let Some(theme) = &self.syntax_theme {
            settings.syntax.theme = Some(theme.clone());
        }
        if let Some(padding) = self.padding {
            settings.padding = PaddingOption::Uniform(padding.into());
        }
        if let Some(style) = &self.window_style {
            settings.window.style = style.clone();
        }
        settings.window.enabled = self.window;
        settings.window.shadow = self.window_shadow;
        if let Some(margin) = self.window_margin {
            settings.window.margin = Some(PaddingOption::Uniform(margin.into()));
        }
        settings.mode = self.mode;
        settings.animation.fps = self.fps;
        settings.animation.crossfade = self.crossfade;
        settings.animation.max_idle = self.max_idle;

        settings
    }
}

#[derive(Args)]
pub struct BootstrapArgs {
    /// Configuration file path.
    #[arg(long, value_name = "FILE", env = "TERMFRAME_CONFIG", num_args = 1)]
    pub config: Vec<String>,
}

/// Terminal output snapshot tool.
#[derive(Parser)]
#[clap(version, disable_help_flag = true)]
pub struct BootstrapOpt {
    #[command(flatten)]
    pub args: BootstrapArgs,
}

impl BootstrapOpt {
    /// Parses the command line arguments and returns a `BootstrapOpt` instance.
    ///
    /// # Returns
    ///
    /// A `BootstrapOpt` instance containing the parsed arguments.
    pub fn parse() -> Self {
        Self::parse_from(Self::args())
    }

    /// Retrieves the command line arguments.
    ///
    /// # Returns
    ///
    /// A vector of strings representing the command line arguments.
    pub fn args() -> Vec<String> {
        let mut args = wild::args();
        let Some(first) = args.next() else {
            return vec![];
        };

        let mut result = vec![first];
        let mut follow_up = false;

        for arg in args {
            match (arg.as_bytes(), follow_up) {
                (b"--", _) => {
                    break;
                }
                ([b'-', b'-', b'c', b'o', b'n', b'f', b'i', b'g', b'=', ..], _) => {
                    result.push(arg);
                    follow_up = false;
                }
                (b"--config", _) => {
                    result.push(arg);
                    follow_up = true;
                }
                ([b'-'], true) => {
                    result.push(arg);
                    follow_up = false;
                }
                ([b'-', ..], true) => {
                    follow_up = false;
                }
                (_, true) => {
                    result.push(arg);
                    follow_up = false;
                }
                _ => {}
            }
        }

        result
    }
}

/// Command-line usage that lets the user do what is requested.
pub fn usage(request: UsageRequest) -> Option<UsageResponse> {
    match request {
        UsageRequest::ListThemes => Some(("--list-themes".into(), "".into())),
        UsageRequest::ListWindowStyles => Some(("--list-window-styles".into(), "".into())),
        UsageRequest::RenderCast(path) => Some((
            "--cast".into(),
            shell_escape::escape(path.to_string_lossy().into_owned().into())
                .into_owned()
                .into(),
        )),
        UsageRequest::SampleRate => Some(("--fps".into(), "".into())),
        UsageRequest::StartAt => Some(("--start-at".into(), "".into())),
    }
}

pub type ThemeTagSet = EnumSet<config::theme::Tag>;
pub type Dimension<T> = config::Dimension<T>;

/// Font weight option.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FontWeight {
    Normal,
    Bold,
    Fixed(u16),
}

impl From<config::FontWeight> for FontWeight {
    fn from(weight: config::FontWeight) -> Self {
        match weight {
            config::FontWeight::Normal => Self::Normal,
            config::FontWeight::Bold => Self::Bold,
            config::FontWeight::Fixed(weight) => Self::Fixed(weight),
        }
    }
}

impl From<FontWeight> for config::FontWeight {
    fn from(weight: FontWeight) -> Self {
        match weight {
            FontWeight::Normal => Self::Normal,
            FontWeight::Bold => Self::Bold,
            FontWeight::Fixed(weight) => Self::Fixed(weight),
        }
    }
}

impl FromStr for FontWeight {
    type Err = String;

    /// Parses a string into a `FontWeight`.
    ///
    /// # Arguments
    ///
    /// * `s` - The string to parse.
    ///
    /// # Returns
    ///
    /// A `Result` containing the parsed `FontWeight` or an error message.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "normal" => Ok(Self::Normal),
            "bold" => Ok(Self::Bold),
            s => match s.parse() {
                Ok(weight) => Ok(Self::Fixed(weight)),
                Err(_) => Err(format!("Invalid font weight: {s}")),
            },
        }
    }
}

impl fmt::Display for FontWeight {
    /// Formats the `FontWeight` for display.
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter.
    ///
    /// # Returns
    ///
    /// A `fmt::Result`.
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Normal => write!(f, "normal"),
            Self::Bold => write!(f, "bold"),
            Self::Fixed(weight) => write!(f, "{weight}"),
        }
    }
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpVerbosity {
    Short,
    Long,
}

/// Trims whitespace from a string.
///
/// # Arguments
///
/// * `s` - The string to trim.
///
/// # Returns
///
/// A `Result` containing the trimmed string or an error message.
fn trim(s: &str) -> Result<String, String> {
    Ok(s.trim().to_string())
}

/// Retrieves the global settings.
///
/// # Returns
///
/// A reference to the global `Settings`.
fn cfg() -> &'static Settings {
    config::global::get()
}

/// Parses a recording timestamp, in seconds.
fn parse_start_at(value: &str) -> Result<f64, String> {
    let seconds = value.parse::<f64>().map_err(|err| err.to_string())?;
    Duration::try_from_secs_f64(seconds).map_err(|err| err.to_string())?;
    Ok(seconds)
}

/// Path that stands for the standard input or output.
const STDIO: &str = "-";

#[cfg(test)]
mod tests;
