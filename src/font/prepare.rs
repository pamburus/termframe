use std::{borrow::Cow, collections::HashMap, rc::Rc};

use anyhow::Context;
use base64::prelude::*;
use bitvec::prelude::*;
use rayon::prelude::*;

use crate::{
    Convert,
    config::Settings,
    error::Result,
    font::{
        self, CharSet, CharSetFn, FontFace, FontFile, FontMetrics, FontOptions, FontStyle,
        FontWeight, RasterFonts,
    },
    fontformat::FontFormat,
};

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
    title: Option<&str>,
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
    title: Option<&str>,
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

enum Preparation {
    ScreenSvg,
    StillSvg,
    StillRaster,
}

fn prepare_with(
    settings: &Settings,
    text: &str,
    title: Option<&str>,
    title_families: &[String],
    preparation: Preparation,
    load: impl Fn(&str) -> Result<FontFile> + Sync,
) -> Result<(FontOptions, Vec<Vec<u8>>)> {
    // Line breaks separate rows and are not drawn.
    let chars = text.chars().filter(|c| *c != '\n');
    let mut width: Option<f32> = None;
    let mut ascender: f32 = 0.0;
    let mut descender: f32 = 0.0;
    let mut metrics_family = None;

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
    let mut files = configured_files
        .filter(|(family, _)| requested.contains(family))
        .flat_map(|(family, files)| files.iter().rev().map(move |file| (family, file)))
        .collect::<Vec<_>>()
        .into_par_iter()
        .map(|(family, file)| {
            load(file)
                .with_context(|| format!("failed to load font {file}"))
                .map(|file| (family, file))
        })
        .collect::<Result<Vec<_>, _>>()?;

    files.sort_by_key(|(family, _)| {
        requested
            .iter()
            .position(|f| f == *family)
            .map(|i| -(i as i64))
    });

    let mut fonts = Vec::new();

    for (family, file) in &files {
        let font = file
            .font()
            .with_context(|| format!("failed to parse font {}", file.location()))?;
        let url = file.location().to_url()?.to_string();
        fonts.push((url, family, font));
    }

    let mut used: HashMap<char, BitVec> = HashMap::new();

    for ch in chars.chain(
        title
            .into_iter()
            .flat_map(|title| title.chars().chain(std::iter::once('…'))),
    ) {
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
        } else if families.contains(family) {
            width = Some(font.width());
            ascender = font.ascender();
            descender = font.descender();
            metrics_family = Some(**family);
        } else {
            metrics_match = false;
        }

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
        FontMetrics {
            width,
            ascender,
            descender,
        }
    } else {
        DEFAULT_FONT_METRICS
    };

    if let Some(preferred) = preferred
        && metrics_family.map(String::as_str) != Some(preferred)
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
                faces[i].format.unwrap_or(FontFormat::Ttf).mime(),
                BASE64_STANDARD.encode(data)
            );
        }
    }

    let data = if retain_original {
        files.iter().map(|(_, file)| file.data().to_vec()).collect()
    } else {
        Vec::new()
    };
    Ok((
        FontOptions {
            family: families,
            size: settings.font.size.into(),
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
    url: &mut String,
    font: &mut font::Font,
    chars: Rc<dyn CharSet>,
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
        url: url.clone(),
        chars,
        metrics_match,
    }
}

const DEFAULT_FONT_METRICS: FontMetrics = FontMetrics {
    width: 0.6,
    ascender: 1.02,
    descender: -0.3,
};
