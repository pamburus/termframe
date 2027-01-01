use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    rc::Rc,
};

use anyhow::Context;
use base64::prelude::*;
use bitvec::prelude::*;
use rayon::prelude::*;

use crate::{
    Convert,
    config::{FontSource, Settings, UnicodeRange},
    error::Result,
    font::{
        self, CharSet, CharSetFn, FontFace, FontFile, FontMetrics, FontOptions, FontStyle,
        FontWeight, RasterFonts,
    },
    fontformat::FontFormat,
};

/// Fits a title given the font size in pixels and terminal advance in em.
#[derive(Clone, Copy)]
pub struct TitleLayout<'a> {
    pub text: &'a str,
    pub fit: &'a dyn Fn(&str, f32, f32) -> String,
}

/// Creates font options based on the settings and the text to render
pub fn prepare(
    settings: &Settings,
    text: &str,
    load: impl Fn(&str) -> Result<FontFile> + Sync,
) -> Result<FontOptions> {
    prepare_with(settings, text, None, &[], Preparation::ScreenSvg, load)
        .map(|(options, _)| options)
}

/// Prepares font faces for an SVG, including its window title when shown.
pub fn prepare_for_svg(
    settings: &Settings,
    text: &str,
    title: Option<TitleLayout<'_>>,
    title_families: &[String],
    load: impl Fn(&str) -> Result<FontFile> + Sync,
) -> Result<FontOptions> {
    prepare_with(
        settings,
        text,
        title,
        title_families,
        Preparation::StillSvg,
        load,
    )
    .map(|(options, _)| options)
}

/// Prepares font faces with their original bytes for native drawing.
pub fn prepare_for_raster(
    settings: &Settings,
    text: &str,
    title: Option<TitleLayout<'_>>,
    title_families: &[String],
    load: impl Fn(&str) -> Result<FontFile> + Sync,
) -> Result<RasterFonts> {
    let (options, data) = prepare_with(
        settings,
        text,
        title,
        title_families,
        Preparation::StillRaster,
        load,
    )?;
    Ok(RasterFonts { options, data })
}

struct LoadedFace<'a> {
    index: usize,
    family: &'a str,
    range: Option<&'a UnicodeRange>,
    file: FontFile,
}

impl LoadedFace<'_> {
    fn parse(&self) -> Result<(&Self, font::Font<'_>)> {
        let font = self
            .file
            .font()
            .with_context(|| format!("failed to parse font {}", self.file.location()))?;
        Ok((self, font))
    }
}

enum Preparation {
    ScreenSvg,
    StillSvg,
    StillRaster,
}

fn prepare_with(
    settings: &Settings,
    text: &str,
    title: Option<TitleLayout<'_>>,
    title_families: &[String],
    preparation: Preparation,
    load: impl Fn(&str) -> Result<FontFile> + Sync,
) -> Result<(FontOptions, Vec<Vec<u8>>)> {
    // Line breaks separate rows and are not drawn.
    let chars = text.chars().filter(|c| *c != '\n').collect::<HashSet<_>>();
    let families = settings.font.family.resolve();
    let use_nested_fallbacks = !matches!(preparation, Preparation::ScreenSvg);
    let families = if use_nested_fallbacks {
        font::family_stack(&families, &settings.fonts)
    } else {
        families
    };
    let preferred = families.first().map(String::as_str);
    let title_families = if title.is_some() { title_families } else { &[] };
    let mut requested = families.clone();
    for family in title_families {
        if !requested.contains(family) {
            requested.push(family.clone());
        }
    }

    let configured_files = settings.fonts.iter().flat_map(|font| {
        std::iter::once((&font.family, &font.files)).chain(
            font.fallback
                .iter()
                .filter(|_| use_nested_fallbacks && requested.contains(&font.family))
                .map(|fallback| (&fallback.family, &fallback.files)),
        )
    });
    // Keep the original tie order even when title-only files load in a second pass.
    let mut sources = configured_files
        .filter(|(family, _)| requested.contains(family))
        .flat_map(|(family, files)| files.iter().rev().map(move |file| (family, file)))
        .collect::<Vec<_>>();
    sources
        .sort_by_key(|(family, _)| std::cmp::Reverse(requested.iter().position(|f| f == *family)));
    let (screen, deferred): (Vec<_>, Vec<_>) =
        sources
            .into_iter()
            .enumerate()
            .partition(|(_, (family, file))| {
                families.contains(family)
                    && file
                        .parts()
                        .1
                        .is_none_or(|range| chars.iter().any(|&ch| range.contains(ch)))
            });
    let load_files = |sources: Vec<_>| {
        sources
            .into_par_iter()
            .map(|(index, (family, file)): (usize, (&String, &FontSource))| {
                let (source, range) = file.parts();
                load(source)
                    .with_context(|| format!("failed to load font {source}"))
                    .map(|file| LoadedFace {
                        family,
                        file,
                        range,
                        index,
                    })
            })
            .collect::<Result<Vec<_>, _>>()
    };
    let screen_files = load_files(screen)?;
    let mut screen_fonts = screen_files
        .iter()
        .map(LoadedFace::parse)
        .collect::<Result<Vec<_>>>()?;
    // Title-only faces must never determine the terminal geometry used to fit the title.
    let metrics_family = screen_fonts.last().map(|(face, _)| face.family);
    let metrics = if let Some((_, font)) = screen_fonts.last_mut() {
        FontMetrics {
            width: font.width(),
            ascender: font.ascender(),
            descender: font.descender(),
        }
    } else {
        DEFAULT_FONT_METRICS
    };
    let size = settings.font.size.into();
    let title_chars = title
        .map(|title| (title.fit)(title.text, size, metrics.width))
        .unwrap_or_default()
        .chars()
        .collect::<HashSet<_>>();
    let titles = deferred
        .into_iter()
        .filter(|(_, (family, file))| {
            title_families.contains(family)
                && file
                    .parts()
                    .1
                    .is_none_or(|range| title_chars.iter().any(|&ch| range.contains(ch)))
        })
        .collect();
    let title_files = load_files(titles)?;
    let mut fonts = screen_fonts;
    for face in &title_files {
        fonts.push(face.parse()?);
    }
    fonts.sort_by_key(|(face, _)| face.index);

    let mut used: HashMap<char, BitVec> = HashMap::new();

    // Preserve the original subset inputs for unrestricted faces.
    let original_title = title
        .into_iter()
        .flat_map(|title| title.text.chars().chain(['…']))
        .collect::<HashSet<_>>();
    for &ch in chars.union(&original_title) {
        let visible = chars.contains(&ch) || title_chars.contains(&ch);
        let mut bitmap = BitVec::repeat(false, fonts.len());
        for (i, (face, font)) in fonts.iter_mut().enumerate() {
            if face.range.is_none_or(|range| visible && range.contains(ch)) && font.has_char(ch) {
                bitmap.set(i, true);
            }
        }

        log::debug!("provided by fonts {bitmap:?}: char {ch:<2} {ch:?}");
        used.insert(ch, bitmap);
    }

    let mut faces = Vec::new();
    let used = Rc::new(used);

    for (i, (loaded, font)) in fonts.iter_mut().enumerate() {
        let url = loaded.file.location().to_url()?.to_string();
        let metrics_match = metrics_family.is_some() && metrics.width == font.width();
        let used = used.clone();
        let chars = Rc::new(CharSetFn::new(move |ch| {
            used.get(&ch)
                .and_then(|bitmap| bitmap.get(i).as_deref().copied())
                .unwrap_or(false)
        }));

        let face = make_font_face(
            loaded.family,
            &url,
            font,
            chars,
            loaded.range.cloned(),
            metrics_match,
        );

        log::debug!(
            "font face #{i:02}: weight={weight:?} style={style:?} url={url:?}",
            weight = face.weight,
            style = face.style
        );

        faces.push(face);
    }

    for (i, (loaded, font)) in fonts.iter_mut().enumerate() {
        log::debug!(
            "font face info #{i:02}: configured-family={cf:?} family={family:?} name={name:?}",
            family = font.family(),
            name = font.name(),
            cf = loaded.family,
        );
    }

    if let Some(preferred) = preferred
        && !settings
            .fonts
            .iter()
            .any(|face| face.family == preferred && !face.files.is_empty())
        && metrics_family != Some(preferred)
    {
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
    let retain_original = matches!(preparation, Preparation::StillRaster);
    if !retain_original && settings.rendering.svg.embed_fonts {
        for (i, (loaded, font)) in fonts.iter_mut().enumerate() {
            let data = if settings.rendering.svg.subset_fonts {
                let chars = used
                    .iter()
                    .filter(|x| x.1.get(i).as_deref().copied().unwrap_or(false))
                    .map(|x| *x.0);
                let data = font.subset(chars)?;
                faces[i].format = Some(FontFormat::Ttf);
                Cow::Owned(data)
            } else {
                Cow::Borrowed(loaded.file.data())
            };
            log::debug!(
                "prepare font face #{i:02} to be embedded: {len} bytes",
                len = data.len()
            );
            faces[i].url = format!(
                "data:{};base64,{}",
                faces[i].format.unwrap_or(FontFormat::Ttf).mime(),
                BASE64_STANDARD.encode(data)
            );
        }
    }

    let data = if retain_original {
        fonts
            .iter()
            .map(|(loaded, _)| loaded.file.data().to_vec())
            .collect()
    } else {
        Vec::new()
    };
    Ok((
        FontOptions {
            family: families,
            size,
            metrics,
            faces,
            weights: settings.font.weights.convert(),
        },
        data,
    ))
}

/// Creates a font face based on the provided parameters
fn make_font_face(
    family: &str,
    url: &str,
    font: &mut font::Font,
    chars: Rc<dyn CharSet>,
    unicode_range: Option<UnicodeRange>,
    metrics_match: bool,
) -> FontFace {
    if let Some(ff) = font.family()
        && ff != family
    {
        log::warn!("font family mismatch for {url}: expected {family:?}, got {ff:?}",);
    }

    FontFace {
        family: family.to_owned(),
        weight: if let Some((min, max)) = font.weight_axis() {
            FontWeight::Variable(f32::from(min) as u16, f32::from(max) as u16)
        } else if font.bold() {
            FontWeight::Bold
        } else if font.weight() == 400 {
            FontWeight::Normal
        } else {
            FontWeight::Fixed(font.weight())
        },
        style: if font.italic() {
            Some(FontStyle::Italic)
        } else if font.has_italic_axis() {
            None
        } else {
            Some(FontStyle::Normal)
        },
        format: font.format(),
        url: url.to_owned(),
        chars,
        unicode_range,
        metrics_match,
    }
}

const DEFAULT_FONT_METRICS: FontMetrics = FontMetrics {
    width: 0.6,
    ascender: 1.02,
    descender: -0.3,
};
