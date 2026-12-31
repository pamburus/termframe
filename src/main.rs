// std imports
use std::{
    io::{self, IsTerminal, stdout},
    process,
    rc::Rc,
    sync::mpsc::channel,
    thread,
    time::Duration,
};

// third-party imports
use clap::Parser;
use enumset_ext::EnumSetExt;
use env_logger::{self as logger};
use itertools::Itertools;

// local imports
use termframe::{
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
    help, syntax,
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

        let settings = opt.patch(defaults.clone());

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

        let mut appearance = Appearance {
            drawing: (&settings).into(),
            theme,
            window,
            mode,
        };
        if let Some((source, request)) = opt.animation() {
            let options = animate::Options {
                appearance,
                env: &settings.env,
                timing: settings.animation,
            };
            let fonts = |text: &str| font::prepare(&settings, text, |file| self.load_font(file));
            return match source {
                cli::AnimationSource::CastStdin => animate::run_redirected_cast(
                    request,
                    options,
                    fonts,
                    || io::stdin().lock(),
                    same_file::Handle::stdin().ok(),
                ),
                cli::AnimationSource::CastFile(path) => {
                    animate::run_file_cast(path, request, options, fonts)
                }
                cli::AnimationSource::Record(command) => animate::record_with(
                    command.as_deref(),
                    request,
                    options,
                    fonts,
                    animate::LiveRecorder::new(
                        |command, started| {
                            termination::with_sigterm_cleanup(|cancelled| {
                                cast::record_with_cancellation(command, started, cancelled)
                            })
                        },
                        animate::Notices::write(write_notice),
                    )
                    .with_backend("asciinema"),
                ),
            };
        }

        let title_families =
            font::family_stack(&appearance.window.title.font.family, &settings.fonts);
        appearance
            .window
            .title
            .font
            .family
            .clone_from(&title_families);

        let output = opt.output();
        let png = match opt.output_format() {
            cli::OutputFormat::Svg => None,
            cli::OutputFormat::Png => Some(termframe::render::png::Options::new(
                opt.scale,
                opt.base_dpi,
            )?),
        };

        let mut reader;
        let source = if let Some(program) = opt.command.as_deref() {
            screenshot::Source::Command {
                program,
                args: &opt.args,
                prompt: opt.show_command.then_some(opt.command_prompt.as_str()),
                timeout: Duration::from_secs(opt.timeout),
                on_timeout: warn_timeout,
            }
        } else {
            let stdin = io::stdin();
            if stdin.is_terminal() {
                return Ok(cli::Opt::command_with_settings(&defaults).print_help()?);
            }
            reader = stdin.lock();
            screenshot::Source::Redirected(&mut reader)
        };

        let request = screenshot::Request {
            source,
            width: opt.width,
            height: opt.height,
            title: opt.title,
            output,
        };
        let options = screenshot::Options {
            appearance,
            env: settings.env.clone(),
            syntax: settings.syntax.clone(),
        };
        if let Some(png) = png {
            screenshot::run_png(
                request,
                options,
                |text, title| {
                    font::prepare_for_raster(&settings, text, title, &title_families, |file| {
                        self.load_font(file)
                    })
                },
                png,
            )
        } else {
            screenshot::run(request, options, |text, title| {
                font::prepare_for_svg(&settings, text, title, &title_families, |file| {
                    self.load_font(file)
                })
            })
        }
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

// A caller may wait for the screenshot before draining stderr. Give the logger
// a chance to finish without holding up the screenshot on a full pipe.
fn warn_timeout(error: termframe::term::Error) {
    let (done, completion) = channel();
    let _ = thread::Builder::new().spawn(move || {
        log::warn!("{error}. Output may be incomplete. Increase --timeout to allow more time.");
        let _ = done.send(());
    });
    let _ = completion.recv_timeout(Duration::from_millis(250));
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

const TERMFRAME_DEBUG_LOG: &str = "TERMFRAME_DEBUG_LOG";

/// Writes from a notice worker without holding the lock used by diagnostics.
#[cfg(unix)]
fn write_notice(message: &str) {
    use std::{io::Write, os::fd::AsFd};

    let _ = io::stderr()
        .as_fd()
        .try_clone_to_owned()
        .and_then(|fd| std::fs::File::from(fd).write_all(format!("{message}\n").as_bytes()));
}

#[cfg(not(unix))]
fn write_notice(message: &str) {
    use std::io::Write;

    let _ = writeln!(io::stderr().lock(), "{message}");
}
