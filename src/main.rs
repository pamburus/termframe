// std imports
use std::{
    borrow::Cow,
    collections::HashMap,
    io::{self, IsTerminal, stdout},
    process,
    rc::Rc,
};

// third-party imports
use anyhow::Context;
use base64::prelude::*;
use bitvec::prelude::*;
use clap::Parser;
use enumset_ext::EnumSetExt;
use env_logger::{self as logger};
use itertools::Itertools;
use rayon::prelude::*;

// local imports
use termframe::{
    Convert,
    app::{animate, screenshot},
    appearance::Appearance,
    cast, cli,
    config::{
        self, Load, Patch, Settings, app_dirs, load::ItemInfo, theme::ThemeConfig,
        winstyle::WindowStyleConfig,
    },
    diagnostics::{self, AppInfoProvider, UsageRequest, UsageResponse},
    error::Result,
    font::{self, CachedDownloader, FontFile},
    fontformat::FontFormat,
    help,
    render::{self, CharSet, CharSetFn},
    syntax,
    theme::{AdaptiveTheme, Theme},
};

mod termination;

/// Entry point of the application
fn main() {
    let app = App::new();

    if let Err(err) = app.run() {
        let _ = diagnostics::write_error(&mut io::stderr(), &err, &AppInfo);
        process::exit(1);
    }
}

/// Provides application-specific information
struct AppInfo;

impl AppInfoProvider for AppInfo {
    /// Suggests usage information based on the request
    fn usage_suggestion(&self, request: UsageRequest) -> Option<UsageResponse> {
        cli::usage(request)
    }
}

/// Represents the application
struct App {
    font_http: Option<CachedDownloader>,
}

impl App {
    /// Creates a new instance of the application
    fn new() -> Self {
        let font_http = app_dirs().map(|dirs| CachedDownloader::new(&dirs.cache_dir));

        Self { font_http }
    }

    /// Runs the application
    fn run(&self) -> Result<()> {
        #[cfg(windows)]
        let args: Vec<_> = wild::args().map(std::ffi::OsString::from).collect();
        #[cfg(not(windows))]
        let args: Vec<_> = wild::args_os().collect();
        let defaults = bootstrap(&args)?;

        let opt =
            cli::Opt::try_parse_with_settings(&defaults, args).unwrap_or_else(|err| err.exit());

        if let Some(verbosity) = opt.help {
            let command = || cli::Opt::command_with_settings(&defaults);
            match verbosity {
                cli::HelpVerbosity::Short => command().print_help()?,
                cli::HelpVerbosity::Long => command().print_long_help()?,
            };
            return Ok(());
        }

        if let Some(shell) = opt.shell_completions {
            print_shell_completions(shell, &defaults);
            return Ok(());
        }
        if opt.man_page {
            return print_man_page(&defaults);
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
            return list_fonts(&defaults);
        }

        let settings = Rc::new(opt.patch(defaults.clone()));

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

        let appearance = Appearance {
            settings: settings.clone(),
            theme,
            window,
            mode,
        };
        let fonts = |text: &str| self.make_font_options(&settings, text);
        if let Some(request) = opt.animation() {
            return match request.source {
                animate::Source::Cast(_) => animate::run(request, appearance, fonts),
                animate::Source::Record { .. } => animate::run_with_recorder(
                    request,
                    appearance,
                    fonts,
                    Some("asciinema"),
                    |command, started| {
                        termination::with_sigterm_cleanup(|cancelled| {
                            cast::record_with_cancellation(command, started, cancelled)
                        })
                    },
                ),
            };
        }

        let stdin = io::stdin();
        let mut reader;
        let source = if let Some(program) = opt.command.as_deref() {
            screenshot::Source::Command {
                program,
                args: &opt.args,
                prompt: opt.show_command.then_some(opt.command_prompt.as_str()),
                timeout: std::time::Duration::from_secs(opt.timeout),
            }
        } else {
            if stdin.is_terminal() {
                return Ok(cli::Opt::command_with_settings(&defaults).print_help()?);
            }
            reader = stdin.lock();
            screenshot::Source::Redirected(&mut reader)
        };

        let output = opt.output();
        screenshot::run(
            screenshot::Request {
                source,
                width: opt.width,
                height: opt.height,
                title: opt.title,
                output,
            },
            appearance,
            fonts,
        )
    }

    /// Creates font options based on the settings and the text to render
    fn make_font_options(&self, settings: &Settings, text: &str) -> Result<render::FontOptions> {
        // Line breaks separate rows and are not drawn.
        let chars = text.chars().filter(|c| *c != '\n');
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
                if let Some(downloader) = &self.font_http {
                    Ok(downloader.load(url)?)
                } else {
                    Ok(FontFile::load_url(url)?)
                }
            }
        }
    }
}

/// Prints the manual page
fn print_man_page(settings: &Settings) -> Result<()> {
    let man = clap_mangen::Man::new(cli::Opt::command_with_settings(settings));
    man.render(&mut stdout())?;
    Ok(())
}

/// Prints shell completions for the specified shell
fn print_shell_completions(shell: clap_complete::Shell, settings: &Settings) {
    let mut cmd = cli::Opt::command_with_settings(settings);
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
fn bootstrap(args: &[std::ffi::OsString]) -> Result<Settings> {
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

    let opt =
        cli::BootstrapOpt::parse_from(cli::BootstrapOpt::select_args(args.iter().cloned())).args;

    let (offset, no_default_configs) = opt
        .config
        .iter()
        .rposition(|x| x.is_empty() || x == "-")
        .map(|x| (x + 1, true))
        .unwrap_or_default();
    let configs = &opt.config[offset..];

    Ok(config::at(configs).no_default(no_default_configs).load()?)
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
