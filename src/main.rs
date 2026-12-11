// std imports
use std::{
    borrow::Cow,
    collections::HashMap,
    io::{self, IsTerminal, stdout},
    path::Path,
    process,
    rc::Rc,
};

// third-party imports
use anyhow::Context;
use base64::prelude::*;
use bitvec::prelude::*;
use clap::{CommandFactory, Parser};
use csscolorparser::Color;
use enumset_ext::EnumSetExt;
use env_logger::{self as logger};
use itertools::Itertools;
use portable_pty::CommandBuilder;
use rayon::prelude::*;

// local imports
use config::{
    Load, Patch, Settings, app_dirs, load::ItemInfo, theme::ThemeConfig,
    winstyle::WindowStyleConfig,
};
use error::{AppInfoProvider, Error, Result, UsageRequest, UsageResponse};
use font::FontFile;
use fontformat::FontFormat;
use render::{CharSet, CharSetFn, svg::SvgRenderer};
use term::Terminal;
use termframe::syntax;
use termwiz::color::SrgbaTuple;
use theme::{AdaptiveTheme, Theme};

// private modules
mod appdirs;
mod cast;
mod cli;
mod command;
mod config;
mod error;
mod font;
mod fontformat;
mod help;
mod render;
mod term;
mod theme;
mod ureqmw;
mod xerr;

/// Entry point of the application
fn main() {
    let app = App::new();

    if let Err(err) = app.run() {
        err.log(&AppInfo);
        process::exit(1);
    }
}

/// Provides application-specific information
struct AppInfo;

impl AppInfoProvider for AppInfo {
    /// Suggests usage information based on the request
    fn usage_suggestion(&self, request: UsageRequest) -> Option<UsageResponse> {
        match request {
            UsageRequest::ListThemes => Some(("--list-themes".into(), "".into())),
            UsageRequest::ListWindowStyles => Some(("--list-window-styles".into(), "".into())),
            UsageRequest::RenderCast(path) => Some((
                "--cast".into(),
                shell_escape::escape(path.to_string_lossy().into_owned().into())
                    .into_owned()
                    .into(),
            )),
        }
    }
}

/// Represents the application
struct App {
    font_http: Option<(ureq::Agent, ureqmw::cache::CacheMiddleware)>,
}

impl App {
    /// Creates a new instance of the application
    fn new() -> Self {
        let font_http = app_dirs().map(|dirs| {
            let agent = ureq::Agent::config_builder()
                .tls_config(ureqmw::proxy::tls_config())
                .build()
                .new_agent();
            (agent, ureqmw::cache::new(&dirs.cache_dir))
        });

        Self { font_http }
    }

    /// Runs the application
    fn run(&self) -> Result<()> {
        let settings = bootstrap()?;

        let opt = cli::Opt::parse_from(wild::args());

        if let Some(verbosity) = opt.help {
            let command = || cli::Opt::command();
            match verbosity {
                cli::HelpVerbosity::Short => command().print_help()?,
                cli::HelpVerbosity::Long => command().print_long_help()?,
            };
            return Ok(());
        }

        if let Some(shell) = opt.shell_completions {
            print_shell_completions(shell);
            return Ok(());
        }
        if opt.man_page {
            return print_man_page();
        }
        if let Some(tags) = opt.list_themes {
            return list_themes(tags);
        }
        if let Some(tags) = opt.list_syntax_themes {
            return list_syntax_themes(tags);
        }
        if opt.list_window_styles {
            return list_window_styles();
        }
        if opt.list_fonts {
            return list_fonts(&settings);
        }

        let settings = Rc::new(opt.patch(settings));

        let mode = settings.mode.into();

        let theme = settings.theme.resolve(mode);
        let theme = if theme == "-" {
            AdaptiveTheme::default().resolve(mode)
        } else {
            log::debug!("use theme {:?}", theme);
            let cfg = ThemeConfig::load_hybrid(theme)?;
            Rc::new(Theme::from_config(cfg.theme.resolve(mode)))
        };
        let window = WindowStyleConfig::load_hybrid(&settings.window.style)?.window;

        if opt.record || opt.cast.is_some() {
            let output = Self::output_path(opt.output.as_deref().map(Path::new));
            let (recording, title, recorded) = if let Some(path) = opt.cast.as_deref() {
                let path = Path::new(path);
                // Writing the SVG truncates the output first, so it must not be the recording being read,
                // whether that is named by its path or given on stdin.
                // Only regular files are opened for the comparison: opening a named pipe blocks.
                let is_file = |path: &Path| std::fs::metadata(path).is_ok_and(|m| m.is_file());
                let input = || {
                    if path == Path::new("-") {
                        same_file::Handle::stdin().ok()
                    } else {
                        is_file(path)
                            .then(|| same_file::Handle::from_path(path).ok())
                            .flatten()
                    }
                };
                if let Some(output) = output
                    && is_file(output)
                    && let Some(input) = input()
                    && same_file::Handle::from_path(output).is_ok_and(|output| output == input)
                {
                    return Err(anyhow::anyhow!(
                        "the output {} is the cast being rendered; choose another output file",
                        output.display()
                    )
                    .into());
                }
                let title = (path != Path::new("-"))
                    .then(|| cast::default_title(path))
                    .flatten();
                (cast::parse_file(path), title, None)
            } else {
                let command = command::to_title(opt.command.as_deref(), &opt.args);
                let cast::Recorded { recording, cast } = cast::record(command.as_deref(), output)?;
                (recording, command, Some(cast))
            };
            let options = cast::RenderOptions {
                settings,
                theme,
                window,
                mode,
                title: opt.title.or(title),
                max_idle: opt.max_idle,
                crossfade: opt.crossfade / opt.fps,
            };
            let result = recording.map_err(Into::into).and_then(|recording| {
                self.render_cast(&recording, &options, opt.fps, opt.start_at, output)
            });
            // A live session cannot be repeated, so keep it when it could not be turned into an SVG.
            let Err(error) = result else {
                return result;
            };
            let Some(cast) = recorded.filter(|cast| !cast.is_empty()) else {
                return Err(error);
            };
            return match cast::save_cast(&cast) {
                Ok(path) => Err(Error::RecordingSaved {
                    error: Box::new(error),
                    path,
                }),
                Err(save_error) => {
                    log::warn!("failed to save the recording: {save_error:#}");
                    Err(error)
                }
            };
        }

        let mut terminal = Terminal::new(term::Options {
            cols: Some(
                settings
                    .terminal
                    .width
                    .initial_or(opt.width.min().or_else(|| opt.width.max()).unwrap_or(240)),
            ),
            rows: Some(
                settings.terminal.height.initial_or(
                    opt.height
                        .min()
                        .or_else(|| opt.height.max())
                        .unwrap_or(1024),
                ),
            ),
            background: Some(theme.bg.convert()),
            foreground: Some(theme.fg.convert()),
            env: settings.env.clone(),
        });

        let timeout = Some(std::time::Duration::from_secs(opt.timeout));

        if let Some(command) = &opt.command {
            if opt.show_command {
                let theme: Option<syntax::Theme> = settings
                    .syntax
                    .theme
                    .as_ref()
                    .map(|t| t.resolve(mode))
                    .filter(|&name| !matches!(name, "-" | ""))
                    .map(|name| name.parse())
                    .transpose()
                    .map_err(|e: syntax::ThemeParseError| anyhow::anyhow!(e))?;
                if let Some(theme) = &theme {
                    log::debug!("use syntax theme {:?}", theme.display_name());
                }
                let command = command::to_terminal(&opt.command_prompt, command, &opt.args, theme);
                terminal.feed(io::Cursor::new(command), io::sink())?;
            }

            let mut command = CommandBuilder::new(command);
            command.args(&opt.args);
            terminal.run(command, timeout)?;
        } else {
            if io::stdin().is_terminal() {
                return Ok(cli::Opt::command().print_help()?);
            }

            terminal.feed(io::BufReader::new(io::stdin()), io::sink())?;
        }

        let mut resized = false;
        let width = if matches!(opt.width.current, cli::Dimension::Fixed(_)) {
            terminal.surface().dimensions().0 as u16
        } else {
            let width = terminal.recommended_width();
            log::info!("recommended terminal width: {width}");
            opt.width.fit(width)
        };
        if terminal.surface().dimensions().0 as u16 != width {
            terminal.set_width(width);
            resized = true;
        }
        let height = if matches!(opt.height.current, cli::Dimension::Fixed(_)) {
            terminal.surface().dimensions().1 as u16
        } else {
            let height = terminal.recommended_height();
            log::info!("recommended terminal height: {height}");
            opt.height.fit(height)
        };
        if terminal.surface().dimensions().1 as u16 != height {
            resized = true;
        }
        terminal.set_height(height);
        if resized {
            log::info!("resized terminal to {width}x{height}");
        }

        let content = terminal.surface().screen_chars_to_string();

        let options = render::Options {
            settings: settings.clone(),
            font: self.make_font_options(&settings, content.chars().filter(|c| *c != '\n'))?,
            theme,
            window,
            title: opt
                .title
                .or_else(|| command::to_title(opt.command, &opt.args)),
            mode,
            background: Some(terminal.background().convert()),
            foreground: Some(terminal.foreground().convert()),
        };

        let mut output = Self::output(opt.output.as_deref().map(Path::new))?;
        let renderer = SvgRenderer::new(options);
        renderer.render(terminal.surface(), &mut output)?;

        Ok(())
    }

    /// Prepare fonts from all captured screens before writing the animation.
    fn render_cast(
        &self,
        recording: &cast::Recording,
        options: &cast::RenderOptions,
        fps: f64,
        start_at: f64,
        output: Option<&Path>,
    ) -> Result<()> {
        let animated = cast::render_recording(recording, options, fps, start_at, |capture| {
            self.make_font_options(
                &options.settings,
                cast::capture_chars(capture).chars().filter(|c| *c != '\n'),
            )
            .map_err(anyhow::Error::from)
        })?;
        Self::output(output)?.write_all(animated.as_bytes())?;
        Ok(())
    }

    fn output_path(path: Option<&Path>) -> Option<&Path> {
        path.filter(|p| !p.as_os_str().is_empty() && p.as_os_str() != "-")
    }

    fn output(path: Option<&Path>) -> Result<Box<dyn io::Write>> {
        Ok(if let Some(output) = Self::output_path(path) {
            Box::new(std::fs::File::create(output)?)
        } else {
            Box::new(stdout())
        })
    }

    /// Creates font options based on the settings and characters
    fn make_font_options<C>(&self, settings: &Settings, chars: C) -> Result<render::FontOptions>
    where
        C: IntoIterator<Item = char>,
    {
        let mut width: Option<f32> = None;
        let mut ascender: f32 = 0.0;
        let mut descender: f32 = 0.0;
        let mut metrics_family = None;

        let families = settings.font.family.resolve();
        let preferred = settings.font.family.primary();

        let mut files = settings
            .fonts
            .par_iter()
            .filter(|font| families.contains(&font.family))
            .flat_map(|font| {
                font.files
                    .par_iter()
                    .rev()
                    .map(move |file| (&font.family, file))
            })
            .map(|(family, file)| {
                self.load_font(file)
                    .with_context(|| format!("failed to load font {file}"))
                    .map(|file| (family, file))
            })
            .collect::<Result<Vec<_>, _>>()?;

        files.sort_by_key(|(family, _)| {
            families
                .iter()
                .position(|f| f == *family)
                .map(|i| -(i as i64))
        });

        let mut fonts = Vec::new();

        for (family, file) in &files {
            let font = file.font().unwrap();
            let url = file.location().to_url()?.to_string();
            fonts.push((url, family, font));
        }

        let mut used: HashMap<char, BitVec> = HashMap::new();

        for ch in chars {
            if used.contains_key(&ch) {
                continue;
            }

            let mut bitmap = BitVec::repeat(false, fonts.len());
            for (i, (_, _, font)) in fonts.iter_mut().enumerate() {
                if font.has_char(ch) {
                    bitmap.set(i, true);
                }
            }

            log::debug!("provided by fonts {bitmap:?}: char {ch:<2} {ch:?}");
            used.insert(ch, bitmap);
        }

        let mut faces = Vec::new();
        let used = Rc::new(used);

        for (i, (url, family, font)) in fonts.iter_mut().enumerate().rev() {
            let mut metrics_match = true;
            if let Some(width) = &mut width {
                metrics_match = *width == font.width();
            } else {
                width = Some(font.width());
                ascender = font.ascender();
                descender = font.descender();
                metrics_family = Some(**family);
            };

            let used = used.clone();
            let chars = Rc::new(CharSetFn::new(move |ch| {
                used.get(&ch)
                    .and_then(|bitmap| bitmap.get(i).as_deref().copied())
                    .unwrap_or(false)
            }));

            let face = make_font_face(family, url, font, chars, metrics_match);

            log::debug!(
                "font face #{i:02}: weight={weight:?} style={style:?} url={url:?}",
                weight = face.weight,
                style = face.style
            );

            faces.push(face);
        }

        faces.reverse();

        for (i, (_, family, font)) in fonts.iter_mut().enumerate() {
            log::debug!(
                "font face info #{i:02}: configured-family={cf:?} family={family:?} name={name:?}",
                family = font.family(),
                name = font.name(),
                cf = family,
            );
        }

        let metrics = if let Some(width) = width {
            render::FontMetrics {
                width,
                ascender,
                descender,
            }
        } else {
            DEFAULT_FONT_METRICS
        };

        if metrics_family.map(String::as_str) != Some(preferred) {
            let source = match metrics_family {
                Some(family) => format!("metrics of font family {family:?}"),
                None => "generic metrics".to_owned(),
            };
            log::warn!(
                "font family {preferred:?} is not configured in [[fonts]], using {source} instead; add a [[fonts]] entry with its font files to avoid misaligned text"
            );
        }

        log::debug!(
            "font metrics: width={width} ascender={ascender} descender={descender}",
            width = metrics.width,
            ascender = metrics.ascender,
            descender = metrics.descender
        );

        log::debug!(
            "prepare font faces: embed-fonts={e} subset-fonts={s}",
            e = settings.rendering.svg.embed_fonts,
            s = settings.rendering.svg.subset_fonts,
        );
        if settings.rendering.svg.embed_fonts {
            for (i, (_, file)) in files.iter().enumerate() {
                let data = if settings.rendering.svg.subset_fonts {
                    let chars = used
                        .iter()
                        .filter(|x| x.1.get(i).as_deref().copied().unwrap_or(false))
                        .map(|x| *x.0);
                    let data = fonts[i].2.subset(chars)?;
                    faces[i].format = Some(FontFormat::Ttf);
                    Cow::Owned(data)
                } else {
                    Cow::Borrowed(file.data())
                };
                log::debug!(
                    "prepare font face #{i:02} to be embedded: {len} bytes",
                    len = data.len()
                );
                faces[i].url = format!(
                    "data:{};base64,{}",
                    file.format().unwrap_or(FontFormat::Ttf).mime(),
                    BASE64_STANDARD.encode(data)
                );
            }
        }

        Ok(render::FontOptions {
            family: families,
            size: settings.font.size.into(),
            metrics,
            faces,
            weights: settings.font.weights.convert(),
        })
    }

    /// Loads a font file from a given path or URL
    fn load_font<S: AsRef<str>>(&self, file: S) -> Result<FontFile> {
        let file = file.as_ref();
        let location = font::Location::from(file);

        match location {
            font::Location::File(path) => Ok(FontFile::load_file(path)?),
            font::Location::Url(url) => {
                if let Some((agent, cache)) = &self.font_http {
                    Ok(FontFile::load_url_with(url, |url| {
                        cache.get_or_fetch(url, || ureqmw::proxy::get(agent, url))
                    })?)
                } else {
                    Ok(FontFile::load_url(url)?)
                }
            }
        }
    }
}

/// Prints the manual page
fn print_man_page() -> Result<()> {
    let man = clap_mangen::Man::new(cli::Opt::command());
    man.render(&mut stdout())?;
    Ok(())
}

/// Prints shell completions for the specified shell
fn print_shell_completions(shell: clap_complete::Shell) {
    let mut cmd = cli::Opt::command();
    let name = cmd.get_name().to_string();
    clap_complete::generate(shell, &mut cmd, name, &mut stdout());
}

/// Lists available window styles
fn list_window_styles() -> Result<()> {
    list_assets(WindowStyleConfig::list()?)
}

/// Lists available fonts
fn list_fonts(settings: &Settings) -> Result<()> {
    for font in &settings.fonts {
        println!("{}", font.family);
    }
    Ok(())
}

/// Lists available themes based on the provided tags
fn list_themes(tags: Option<cli::ThemeTagSet>) -> Result<()> {
    let items = ThemeConfig::list()?;
    let mut formatter = help::Formatter::new(stdout());

    formatter.format_grouped_list(
        items
            .into_iter()
            .filter(|(name, _)| {
                if let Some(tags) = tags {
                    ThemeConfig::load(name)
                        .ok()
                        .map(|theme| theme.tags.includes(*tags))
                        .unwrap_or(false)
                } else {
                    true
                }
            })
            .sorted_by_key(|x| (x.1.origin, x.0.clone()))
            .chunk_by(|x| x.1.origin)
            .into_iter()
            .map(|(origin, group)| (origin, group.map(|x| x.0))),
    )?;
    Ok(())
}

/// Lists available syntax highlighting themes optionally filtered by tags
fn list_syntax_themes(tags: Option<cli::ThemeTagSet>) -> Result<()> {
    let mut formatter = help::Formatter::new(stdout());

    formatter.format_grouped_list(
        syntax::available_themes()
            .filter(|t| syntax_theme_matches_tags(t.appearance, tags))
            .sorted_by_key(|t| (t.appearance.to_string(), t.name.clone()))
            .chunk_by(|t| t.appearance)
            .into_iter()
            .map(|(appearance, group)| (appearance, group.map(|t| t.name.clone()))),
    )?;
    Ok(())
}

/// Checks if a syntax theme appearance matches the requested tag set.
/// Returns true for all themes when no tags are specified.
fn syntax_theme_matches_tags(
    appearance: syntax::Appearance,
    tags: Option<cli::ThemeTagSet>,
) -> bool {
    let Some(tags) = tags else {
        return true;
    };

    use config::theme::Tag;
    use syntax::Appearance;

    match appearance {
        Appearance::Dark => tags.contains(Tag::Dark),
        Appearance::Light => tags.contains(Tag::Light),
    }
}

/// Lists assets based on the provided items
fn list_assets(items: impl IntoIterator<Item = (String, ItemInfo)>) -> Result<()> {
    let mut formatter = help::Formatter::new(stdout());

    formatter.format_grouped_list(
        items
            .into_iter()
            .sorted_by_key(|x| (x.1.origin, x.0.clone()))
            .chunk_by(|x| x.1.origin)
            .into_iter()
            .map(|(origin, group)| (origin, group.map(|x| x.0))),
    )?;
    Ok(())
}

/// Bootstraps the application settings
fn bootstrap() -> Result<Settings> {
    if std::env::var(TERMFRAME_DEBUG_LOG).is_ok() {
        logger::Builder::from_env(TERMFRAME_DEBUG_LOG)
            .format_timestamp_micros()
            .init();
        log::debug!("logging initialized");
    } else {
        logger::Builder::new()
            .filter_level(log::LevelFilter::Warn)
            .format_timestamp_millis()
            .init()
    }

    let opt = cli::BootstrapOpt::parse().args;

    let (offset, no_default_configs) = opt
        .config
        .iter()
        .rposition(|x| x.is_empty() || x == "-")
        .map(|x| (x + 1, true))
        .unwrap_or_default();
    let configs = &opt.config[offset..];

    let settings = config::at(configs).no_default(no_default_configs).load()?;
    config::global::initialize(settings.clone());

    Ok(settings)
}

/// Creates a font face based on the provided parameters
fn make_font_face(
    family: &str,
    url: &mut String,
    font: &mut font::Font,
    chars: Rc<dyn CharSet>,
    metrics_match: bool,
) -> render::FontFace {
    if let Some(ff) = font.family()
        && ff != family
    {
        log::warn!("font family mismatch for {url}: expected {family:?}, got {ff:?}",);
    }

    render::FontFace {
        family: family.to_owned(),
        weight: if let Some((min, max)) = font.weight_axis() {
            render::FontWeight::Variable(f32::from(min) as u16, f32::from(max) as u16)
        } else if font.bold() {
            render::FontWeight::Bold
        } else if font.weight() == 400 {
            render::FontWeight::Normal
        } else {
            render::FontWeight::Fixed(font.weight())
        },
        style: if font.italic() {
            Some(render::FontStyle::Italic)
        } else if font.has_italic_axis() {
            None
        } else {
            Some(render::FontStyle::Normal)
        },
        format: font.format(),
        url: url.clone(),
        chars,
        metrics_match,
    }
}

const TERMFRAME_DEBUG_LOG: &str = "TERMFRAME_DEBUG_LOG";
const DEFAULT_FONT_METRICS: render::FontMetrics = render::FontMetrics {
    width: 0.6,
    ascender: 1.02,
    descender: -0.3,
};

/// Trait for converting between types
trait Convert<T> {
    fn convert(&self) -> T;
}

impl Convert<render::FontWeight> for config::FontWeight {
    fn convert(&self) -> render::FontWeight {
        match self {
            config::FontWeight::Normal => render::FontWeight::Normal,
            config::FontWeight::Bold => render::FontWeight::Bold,
            config::FontWeight::Fixed(weight) => render::FontWeight::Fixed(*weight),
        }
    }
}

impl Convert<render::FontWeights> for config::FontWeights {
    fn convert(&self) -> render::FontWeights {
        render::FontWeights {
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
