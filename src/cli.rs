// std imports
use std::{
    ffi::{OsStr, OsString},
    fmt,
    path::Path,
    str::FromStr,
    time::Duration,
};

// third-party imports
use clap::{
    ArgAction, Args, Command, CommandFactory, FromArgMatches, Parser, ValueEnum,
    builder::{Styles, styling::AnsiColor},
    value_parser,
};
use clap_complete::Shell;
use clap_settings_derive::SettingsBindings;
use enumset_ext::convert::str::EnumSet;

// local imports
use crate::{
    animate, cast, command,
    config::{
        self, DimensionWithInitial, FontFamilyOption, PaddingOption, Settings, ThemeSetting,
        animation::{Crossfade, Fps, MaxIdle},
    },
    diagnostics::{UsageRequest, UsageResponse},
    output::Output,
};

mod format;
mod id;

pub use format::OutputFormat;

/// Animation source selected by command-line arguments.
pub enum AnimationSource<'a> {
    /// Cast data from standard input.
    CastStdin,
    /// Cast data from a named file.
    CastFile(&'a Path),
    /// Live recording of an encoded command, or of the default shell.
    Record(Option<String>),
}

const OUTPUT_OPTIONS: &str = "Output Options";
const SVG_OPTIONS: &str = "SVG Options";
const PNG_OPTIONS: &str = "PNG Options";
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

#[derive(Parser)]
#[command(about, version, styles = STYLES, disable_help_flag = true)]
struct OptCommand {}

#[derive(Args, SettingsBindings)]
#[settings(type = Settings)]
pub struct Opt {
    #[command(flatten)]
    pub bootstrap: BootstrapArgs,

    /// Terminal width: N|auto|MIN..MAX[:STEP][@INIT].
    #[arg(id = id::WIDTH, overrides_with = id::WIDTH)]
    #[arg(long, short = 'W', value_name = "COLUMNS")]
    #[settings(default = settings.terminal.width)]
    pub width: DimensionWithInitial<u16>,

    /// Terminal height: N|auto|MIN..MAX[:STEP][@INIT].
    #[arg(id = id::HEIGHT, overrides_with = id::HEIGHT)]
    #[arg(long, short = 'H', value_name = "LINES")]
    #[settings(default = settings.terminal.height)]
    pub height: DimensionWithInitial<u16>,

    /// Override padding for the inner text in font size units.
    #[arg(id = id::PADDING, overrides_with = id::PADDING)]
    #[arg(long, value_name = "EM")]
    pub padding: Option<f32>,

    /// Font family.
    ///
    /// Multiple comma separated values can be provided.
    #[arg(id = id::FONT_FAMILY, overrides_with = id::FONT_FAMILY)]
    #[arg(long, value_parser = trim, num_args = 1.., value_delimiter = ',', value_name = "NAME")]
    pub font_family: Vec<String>,

    /// Font size.
    #[arg(id = id::FONT_SIZE, overrides_with = id::FONT_SIZE)]
    #[arg(long, value_name = "SIZE")]
    #[settings(bind = font.size)]
    pub font_size: f32,

    /// Normal font weight.
    #[arg(id = id::FONT_WEIGHT, overrides_with = id::FONT_WEIGHT)]
    #[arg(long, value_name = "WEIGHT")]
    #[settings(bind = font.weights.normal)]
    pub font_weight: FontWeight,

    /// Bright bold text.
    ///
    /// Use bright colors for bold text.
    #[arg(id = id::BOLD_IS_BRIGHT, overrides_with = id::BOLD_IS_BRIGHT)]
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "true",
        hide_possible_values = true,
        value_name = "ENABLED",
    )]
    #[settings(bind = rendering.bold_is_bright)]
    pub bold_is_bright: bool,

    /// Draw box lines, blocks, and symbols as shapes.
    ///
    /// Draws block elements, box-drawing characters, and supported geometric symbols as shapes.
    /// Adjacent blocks and box-drawing characters join without gaps regardless of
    /// the font and line height.
    ///
    /// Set to false to render these characters using fonts.
    #[arg(id = id::BUILTIN_GLYPHS, overrides_with = id::BUILTIN_GLYPHS)]
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "true",
        hide_possible_values = true,
        value_name = "ENABLED",
    )]
    #[settings(bind = rendering.builtin_glyphs)]
    pub builtin_glyphs: bool,

    /// Bold text font weight.
    #[arg(id = id::BOLD_FONT_WEIGHT, overrides_with = id::BOLD_FONT_WEIGHT)]
    #[arg(long, value_name = "WEIGHT")]
    #[settings(bind = font.weights.bold)]
    pub bold_font_weight: FontWeight,

    /// Faint text opacity.
    #[arg(id = id::FAINT_OPACITY, overrides_with = id::FAINT_OPACITY)]
    #[arg(long, value_name = "0..1")]
    #[settings(bind = rendering.faint_opacity)]
    pub faint_opacity: f32,

    /// Faint text font weight.
    #[arg(id = id::FAINT_FONT_WEIGHT, overrides_with = id::FAINT_FONT_WEIGHT)]
    #[arg(long, value_name = "WEIGHT")]
    #[settings(bind = font.weights.faint)]
    pub faint_font_weight: FontWeight,

    /// Line height, factor of the font size.
    #[arg(id = id::LINE_HEIGHT, overrides_with = id::LINE_HEIGHT)]
    #[arg(long, value_name = "FACTOR")]
    #[settings(bind = rendering.line_height)]
    pub line_height: f32,

    /// Appearance.
    ///
    /// Override dark or light mode.
    #[arg(id = id::MODE, overrides_with = id::MODE)]
    #[arg(long, value_name = "MODE", value_enum)]
    #[settings(bind = mode)]
    pub mode: config::mode::ModeSetting,

    /// Color theme.
    #[arg(id = id::THEME, overrides_with = id::THEME)]
    #[arg(long, value_name = "THEME")]
    #[settings(default = settings.theme.clone().normalized())]
    pub theme: ThemeSetting,

    /// Default background opacity.
    ///
    /// Use 0 for a transparent background.
    /// Cells with an explicit background color stay opaque.
    #[arg(id = id::BACKGROUND_OPACITY, overrides_with = id::BACKGROUND_OPACITY)]
    #[arg(long, value_name = "0..1")]
    #[settings(bind = rendering.background_opacity)]
    pub background_opacity: f32,

    /// Enable window.
    #[arg(id = id::WINDOW, overrides_with = id::WINDOW)]
    #[arg(long,
        num_args = 0..=1,
        default_missing_value = "true",
        hide_possible_values = true,
        value_name = "ENABLED",
    )]
    #[settings(bind = window.enabled)]
    pub window: bool,

    /// Enable window shadow.
    #[arg(id = id::WINDOW_SHADOW, overrides_with = id::WINDOW_SHADOW)]
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "true",
        hide_possible_values = true,
        value_name = "ENABLED",
    )]
    #[settings(bind = window.shadow)]
    pub window_shadow: bool,

    /// Override window margin.
    #[arg(id = id::WINDOW_MARGIN, overrides_with = id::WINDOW_MARGIN)]
    #[arg(long, value_name = "PIXELS")]
    pub window_margin: Option<f32>,

    /// Window style.
    #[arg(id = id::WINDOW_STYLE, overrides_with = id::WINDOW_STYLE)]
    #[arg(long, value_name = "NAME")]
    pub window_style: Option<String>,

    /// Window title.
    #[arg(id = id::TITLE, overrides_with = id::TITLE)]
    #[arg(long, value_name = "TITLE")]
    pub title: Option<String>,

    /// Show command.
    ///
    /// Show the executed command in the terminal output.
    #[arg(id = id::SHOW_COMMAND, overrides_with = id::SHOW_COMMAND)]
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "true",
        hide_possible_values = true,
        value_name = "ENABLED"
    )]
    #[settings(default = settings.command.show)]
    pub show_command: bool,

    /// Command prompt to show before the executed command.
    #[arg(id = id::COMMAND_PROMPT, overrides_with = id::COMMAND_PROMPT)]
    #[arg(long, value_name = "PROMPT")]
    #[settings(default = settings.command.prompt)]
    pub command_prompt: String,

    /// Syntax theme.
    #[arg(id = id::SYNTAX_THEME, overrides_with = id::SYNTAX_THEME)]
    #[arg(long_help = format!(
        "Syntax theme.\n\nWhen set, the command is highlighted. Use --{} to see available themes.",
        id::LIST_SYNTAX_THEMES,
    ))]
    #[arg(long, value_name = "THEME")]
    #[settings(optional = settings.syntax.theme.clone().map(ThemeSetting::normalized))]
    pub syntax_theme: Option<ThemeSetting>,

    /// Output file (.png for PNG, '-' for stdout).
    ///
    /// By default, a .png extension selects PNG. Other filenames and stdout
    /// default to SVG. Use --format to override this choice.
    #[arg(id = id::OUTPUT, overrides_with = id::OUTPUT)]
    #[arg(long, short = 'o', value_name = "FILE", help_heading = OUTPUT_OPTIONS)]
    pub output: Option<String>,

    /// Output format.
    ///
    /// Overrides the filename extension. Use -f png to write a PNG to stdout.
    /// Animations require SVG output.
    #[arg(id = id::FORMAT, overrides_with = id::FORMAT)]
    #[arg(long, short = 'f', value_name = "FORMAT", value_enum, help_heading = OUTPUT_OPTIONS)]
    pub format: Option<OutputFormat>,

    /// Embed fonts.
    ///
    /// Embeds the font files into the SVG output if possible.
    ///
    /// Note: make sure the font license allows this type of redistribution.
    #[arg(id = id::EMBED_FONTS, overrides_with = id::EMBED_FONTS)]
    #[arg(
        long,
        help_heading = SVG_OPTIONS,
        num_args = 0..=1,
        default_missing_value = "true",
        hide_possible_values = true,
        value_name = "ENABLED",
    )]
    #[settings(bind = rendering.svg.embed_fonts)]
    pub embed_fonts: bool,

    /// Subset embedded fonts.
    ///
    /// Subsetting fonts can significantly reduce the output SVG size, especially when using large font files with many glyphs.
    ///
    /// Experimental, known to have compatibility issues.
    #[arg(id = id::SUBSET_FONTS, overrides_with = id::SUBSET_FONTS)]
    #[arg(
        long,
        help_heading = SVG_OPTIONS,
        num_args = 0..=1,
        default_missing_value = "true",
        hide_possible_values = true,
        value_name = "ENABLED",
    )]
    #[settings(bind = rendering.svg.subset_fonts)]
    pub subset_fonts: bool,

    /// Choose how SVG palette colors are written.
    ///
    /// Use off or false for direct colors. The bare flag, true and inline put CSS
    /// variables on each terminal. Use stylesheet for a separate CSS rule.
    #[arg(id = id::VAR_PALETTE, overrides_with = id::VAR_PALETTE)]
    #[arg(
        long,
        help_heading = SVG_OPTIONS,
        num_args = 0..=1,
        default_missing_value = "true",
        value_enum,
        value_name = "MODE",
    )]
    #[settings(bind = rendering.svg.var_palette)]
    pub var_palette: config::VarPalette,

    /// Image scale factor.
    ///
    /// Multiply pixel width, height and resolution by this factor. A scale
    /// of 2 doubles each dimension in pixels while preserving physical size
    /// in viewers that use the image resolution. Fractional values are allowed.
    #[arg(id = id::SCALE, overrides_with = id::SCALE)]
    #[arg(
        long,
        value_name = "FACTOR",
        default_value_t = 2.0,
        value_parser = parse_positive_finite,
        allow_negative_numbers = true,
        help_heading = PNG_OPTIONS,
    )]
    pub scale: f32,

    /// Resolution at scale 1.
    ///
    /// The PNG resolution in dots per inch is --base-dpi multiplied by --scale.
    /// The defaults produce a 144 DPI image. Changing only --base-dpi leaves
    /// the rendered pixels unchanged.
    #[arg(id = id::BASE_DPI, overrides_with = id::BASE_DPI)]
    #[arg(
        long,
        value_name = "DPI",
        default_value_t = 72.0,
        value_parser = parse_positive_finite,
        allow_negative_numbers = true,
        help_heading = PNG_OPTIONS,
    )]
    pub base_dpi: f32,

    /// Render asciicast v2 or v3 as SVG (use '-' for stdin).
    #[arg(id = id::CAST)]
    #[arg(
        long,
        value_name = "FILE",
        help_heading = ANIMATION_OPTIONS,
        group = ANIMATION_INPUT,
        conflicts_with_all = [id::COMMAND, id::ARGS, id::WIDTH, id::HEIGHT, id::TIMEOUT, id::SHOW_COMMAND, id::COMMAND_PROMPT]
    )]
    pub cast: Option<String>,

    /// Record with asciinema and render an SVG on exit.
    #[arg(
        long,
        help_heading = ANIMATION_OPTIONS,
        group = ANIMATION_INPUT,
        conflicts_with_all = [id::WIDTH, id::HEIGHT, id::TIMEOUT, id::SHOW_COMMAND, id::COMMAND_PROMPT]
    )]
    pub record: bool,

    /// Sample the terminal at this many frames per second.
    #[arg(id = id::FPS, overrides_with = id::FPS)]
    #[arg(long_help = format!(
        "Sample the terminal at this many frames per second.\n\n\
         Consecutive identical screens share a frame. Maximum: {}.",
        Fps::MAX
    ))]
    #[arg(long, value_name = "FPS", help_heading = ANIMATION_OPTIONS, requires = ANIMATION_INPUT)]
    #[settings(bind = animation.fps)]
    pub fps: Fps,

    /// Crossfade by a fraction of a frame (0 to 1).
    #[arg(id = id::CROSSFADE, overrides_with = id::CROSSFADE)]
    #[arg(long, value_name = "FRACTION", help_heading = ANIMATION_OPTIONS, requires = ANIMATION_INPUT)]
    #[settings(bind = animation.crossfade)]
    pub crossfade: Crossfade,

    /// Cap playback pauses, and hold the final screen this long.
    #[arg(id = id::MAX_IDLE, overrides_with = id::MAX_IDLE)]
    #[arg(long, value_name = "SECONDS", help_heading = ANIMATION_OPTIONS, requires = ANIMATION_INPUT)]
    #[settings(bind = animation.max_idle)]
    pub max_idle: MaxIdle,

    /// Start playback at this recording timestamp.
    ///
    /// Earlier output is replayed to reconstruct the starting screen.
    #[arg(id = id::START_AT)]
    #[arg(
        long,
        default_value = "0",
        value_name = "SECONDS",
        help_heading = ANIMATION_OPTIONS,
        requires = ANIMATION_INPUT,
        value_parser = parse_start_at,
    )]
    pub start_at: f64,

    /// Command timeout.
    #[arg(id = id::TIMEOUT, overrides_with = id::TIMEOUT)]
    #[arg(long, default_value_t = 5, value_name = "SECONDS")]
    pub timeout: u64,

    /// List themes.
    ///
    /// Print available themes optionally filtered by tags and exit.
    #[arg(id = id::LIST_THEMES)]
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
    #[arg(id = id::LIST_SYNTAX_THEMES)]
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
    #[arg(id = id::LIST_WINDOW_STYLES)]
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
        short = 'h',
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
    #[arg(id = id::COMMAND)]
    #[arg(value_name = "COMMAND")]
    pub command: Option<String>,

    /// Arguments provided to the command.
    #[arg(id = id::ARGS)]
    #[arg(value_name = "ARGS", trailing_var_arg(true))]
    pub args: Vec<String>,
}

impl Parser for Opt {}

impl CommandFactory for Opt {
    fn command() -> Command {
        Self::command_with_settings(config::default())
    }

    fn command_for_update() -> Command {
        Self::augment_args_for_update(OptCommand::command()).mut_args(|arg| {
            // Omitted options keep their current values during a partial update.
            let arg = arg.default_value(None);
            // SetTrue supplies an implicit false when the flag is omitted.
            if matches!(arg.get_action(), ArgAction::SetTrue) {
                let num_args = arg.get_num_args().unwrap_or(0.into());
                arg.action(ArgAction::Set)
                    .num_args(num_args)
                    .default_missing_value("true")
            } else {
                arg
            }
        })
    }
}

impl Opt {
    /// Builds the CLI with the defaults for this invocation.
    pub fn command_with_settings(settings: &Settings) -> Command {
        Self::apply_defaults(Self::augment_args(OptCommand::command()), settings)
    }

    /// Parses arguments with the defaults for this invocation.
    pub fn try_parse_with_settings(
        settings: &Settings,
        args: impl IntoIterator<Item = impl Into<OsString> + Clone>,
    ) -> Result<Self, clap::Error> {
        let mut command = Self::command_with_settings(settings);
        let matches = command.try_get_matches_from_mut(args)?;
        let options = Self::from_arg_matches(&matches).map_err(|err| err.format(&mut command))?;
        options.output_format().validate(&matches, &mut command)?;
        Ok(options)
    }

    /// Returns the explicit format or infers it from the filename.
    pub fn output_format(&self) -> OutputFormat {
        self.format
            .unwrap_or_else(|| OutputFormat::infer(self.output.as_deref()))
    }

    /// Returns where the image is written.
    pub fn output(&self) -> Output {
        match self.output.as_deref() {
            None | Some("" | STDIO) => Output::Stdout,
            Some(path) => Output::File(path.into()),
        }
    }

    /// Returns the animation request, if a recording is to be animated.
    pub fn animation(&self) -> Option<(AnimationSource<'_>, animate::Request)> {
        let mut title = self.title.clone();
        let source = if let Some(cast) = &self.cast {
            if cast == STDIO {
                AnimationSource::CastStdin
            } else {
                AnimationSource::CastFile(Path::new(cast))
            }
        } else if self.record {
            title = title.or_else(|| command::to_title(self.command.as_deref(), &self.args));
            AnimationSource::Record(
                self.command
                    .as_deref()
                    .map(|program| cast::encode_command(program, &self.args)),
            )
        } else {
            return None;
        };
        Some((
            source,
            animate::Request {
                output: self.output(),
                title,
                start_at: self.start_at,
            },
        ))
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
        self.patch_bound_settings(&mut settings);

        if !self.font_family.is_empty() {
            settings.font.family = FontFamilyOption::Multiple(self.font_family.clone());
        }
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
        if let Some(margin) = self.window_margin {
            settings.window.margin = Some(PaddingOption::Uniform(margin.into()));
        }

        settings
    }
}

#[derive(Args)]
pub struct BootstrapArgs {
    /// Configuration file path.
    #[arg(id = id::CONFIG)]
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
        Self::select_args(wild::args())
    }

    /// Selects bootstrap arguments from an invocation, including its program name.
    pub fn select_args<T: AsRef<OsStr>>(args: impl IntoIterator<Item = T>) -> Vec<T> {
        let mut args = args.into_iter();
        let Some(first) = args.next() else {
            return vec![];
        };

        let mut result = vec![first];
        let mut follow_up = false;

        let config_flag = format!("--{}", id::CONFIG);
        for arg in args {
            let bytes = arg.as_ref().as_encoded_bytes();
            if bytes == b"--" {
                break;
            }
            match bytes.strip_prefix(config_flag.as_bytes()) {
                Some(b"") => {
                    result.push(arg);
                    follow_up = true;
                    continue;
                }
                Some([b'=', ..]) => {
                    result.push(arg);
                    follow_up = false;
                    continue;
                }
                _ => {}
            }
            match (bytes, follow_up) {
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
    let (id, value) = match request {
        UsageRequest::ListThemes => (id::LIST_THEMES, "".into()),
        UsageRequest::ListWindowStyles => (id::LIST_WINDOW_STYLES, "".into()),
        UsageRequest::RenderCast(path) => (
            id::CAST,
            shell_escape::escape(path.to_string_lossy().into_owned().into())
                .into_owned()
                .into(),
        ),
        UsageRequest::SampleRate => (id::FPS, "".into()),
        UsageRequest::StartAt => (id::START_AT, "".into()),
    };
    Some((format!("--{id}").into(), value))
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

/// Parses a recording timestamp, in seconds.
fn parse_start_at(value: &str) -> Result<f64, String> {
    let seconds = value.parse::<f64>().map_err(|err| err.to_string())?;
    Duration::try_from_secs_f64(seconds).map_err(|err| err.to_string())?;
    Ok(seconds)
}

fn parse_positive_finite(value: &str) -> Result<f32, String> {
    let number: f32 = value
        .parse()
        .map_err(|_| "expected a positive finite number")?;
    if number.is_finite() && number > 0.0 {
        Ok(number)
    } else {
        Err("expected a positive finite number".into())
    }
}

/// Path that stands for the standard input or output.
const STDIO: &str = "-";

#[cfg(test)]
mod tests;
