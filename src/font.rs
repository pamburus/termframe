// std imports
use std::path::{Path, PathBuf};

// third-party imports
use allsorts::{
    binary::read::{ReadScope, ReadScopeOwned},
    font::MatchingPresentation,
    font_data::{DynamicFontTableProvider, FontData},
    subset::{CmapTarget, SubsetProfile, subset},
    tables::{FontTableProvider, NameTable, os2::Os2},
    tag,
};
use anyhow::{Context, anyhow};
use url::Url;

// local imports
use crate::fontformat::FontFormat;

mod color;
mod download;
mod model;
mod prepare;
mod resolve;
pub(crate) mod system;
mod variable;

pub use resolve::family_stack;
pub(crate) use resolve::{
    FontMatcher, ResolvedFace, family_covers_glyph, find_matching_font, find_matching_font_in,
    match_style_first, resolve_face,
};

pub use download::CachedDownloader;
pub use model::{
    CharSet, CharSetFn, FontFace, FontMetrics, FontOptions, FontStyle, FontWeight, FontWeights,
    RasterFonts,
};
pub use prepare::{TitleLayout, prepare, prepare_for_raster, prepare_for_svg};

/// Represents a font file with its location and data.
pub struct FontFile {
    location: Location,
    data: ReadScopeOwned,
}

pub type Result<T> = anyhow::Result<T>;
pub type Fixed = allsorts::tables::Fixed;

impl FontFile {
    /// Load a font file from a given location.
    pub fn load(location: Location) -> Result<Self> {
        match location {
            Location::File(path) => Self::load_file(path),
            Location::Url(url) => Self::load_url(url),
        }
    }

    /// Load a font file from a file path.
    pub fn load_file(path: PathBuf) -> Result<Self> {
        let bytes = std::fs::read(&path)?;
        Self::load_bytes(&bytes, Location::File(path))
    }

    /// Load a font file from raw bytes.
    pub fn load_bytes(bytes: &[u8], location: Location) -> Result<Self> {
        let data = ReadScopeOwned::new(ReadScope::new(bytes));
        Ok(Self { location, data })
    }

    /// Get the raw data of the font file.
    pub fn data(&self) -> &[u8] {
        self.data.scope().data()
    }

    /// Determine the format of the font file.
    pub fn format(&self) -> Option<FontFormat> {
        if self.data().len() < 4 {
            return None;
        }
        match &self.data()[0..4] {
            b"\x00\x01\x00\x00" => Some(FontFormat::Ttf),
            b"OTTO" => Some(FontFormat::Otf),
            b"ttcf" => Some(FontFormat::Ttf),
            b"wOFF" => Some(FontFormat::Woff),
            b"wOF2" => Some(FontFormat::Woff2),
            _ => None,
        }
    }

    /// Get the location of the font file.
    pub fn location(&self) -> &Location {
        &self.location
    }

    /// Get the font object from the font file.
    pub fn font(&self) -> Result<Font<'_>> {
        Self::parse(self.data(), self.format())
    }

    fn parse(bytes: &[u8], format: Option<FontFormat>) -> Result<Font<'_>> {
        let provider = ReadScope::new(bytes)
            .read::<FontData>()?
            .table_provider(0)?;

        let name_data = provider.read_table_data(tag::NAME)?;
        let name_table = ReadScope::new(name_data.as_ref()).read::<NameTable>()?;
        let name = name_table.string_for_id(1);
        let family = name_table.string_for_id(16);

        let inner = allsorts::Font::new(provider)?;
        let Some(os2) = inner.os2_table()? else {
            return Err(anyhow!("No os/2 table found in the font"));
        };
        Ok(Font {
            inner,
            os2,
            format,
            name,
            family,
        })
    }
}

/// Represents the location of a font file, either a file path or a URL.
#[derive(Debug, Clone)]
pub enum Location {
    File(PathBuf),
    Url(Url),
}

impl Location {
    /// Automatically determine the location type from a string.
    pub fn auto<S: AsRef<str>>(s: S) -> Self {
        let s = s.as_ref();

        // An absolute path is checked first, because a Windows path such as
        // `C:\fonts\font.ttf` is also a valid URL with scheme `c`.
        if Path::new(s).is_absolute() {
            return Self::File(PathBuf::from(s));
        }

        match Url::parse(s) {
            Ok(url) => Self::Url(url),
            Err(_) => Self::File(PathBuf::from(s)),
        }
    }

    /// Get the location as a URL, converting a file path to a `file://` URL.
    pub fn to_url(&self) -> Result<Url> {
        match self {
            Self::Url(url) => Ok(url.clone()),
            Self::File(path) => Url::from_file_path(std::path::absolute(path)?)
                .map_err(|()| anyhow!("invalid file path {}", path.display())),
        }
    }
}

impl std::fmt::Display for Location {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::File(path) => write!(f, "{}", path.display()),
            Self::Url(url) => write!(f, "{url}"),
        }
    }
}

impl From<PathBuf> for Location {
    fn from(path: PathBuf) -> Self {
        Self::File(path)
    }
}

impl From<Url> for Location {
    fn from(url: Url) -> Self {
        Self::Url(url)
    }
}

impl From<&str> for Location {
    fn from(s: &str) -> Self {
        Self::auto(s)
    }
}

/// Represents a font with its various properties and methods.
pub struct Font<'a> {
    inner: allsorts::Font<DynamicFontTableProvider<'a>>,
    os2: Os2,
    format: Option<FontFormat>,
    name: Option<String>,
    family: Option<String>,
}

impl Font<'_> {
    /// Get the format of the font.
    pub fn format(&self) -> Option<FontFormat> {
        self.format
    }

    /// Get the family name of the font.
    pub fn family(&self) -> Option<&str> {
        self.family.as_deref()
    }

    /// Get the name of the font.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Get the width of the '0' glyph in the font.
    pub fn width(&mut self) -> f32 {
        let (glyph, _) = self
            .inner
            .lookup_glyph_index('0', MatchingPresentation::Required, None);
        self.inner
            .horizontal_advance(glyph)
            .map(|x| x as f32 / self.em() as f32)
            .unwrap_or(1.0)
    }

    /// Get the ascender value of the font.
    pub fn ascender(&self) -> f32 {
        self.inner.hhea_table.ascender as f32 / self.em() as f32
    }

    /// Get the descender value of the font.
    pub fn descender(&self) -> f32 {
        self.inner.hhea_table.descender as f32 / self.em() as f32
    }

    /// Get the line gap value of the font.
    pub fn line_gap(&self) -> f32 {
        self.inner.hhea_table.line_gap as f32 / self.em() as f32
    }

    /// Get the weight class of the font.
    pub fn weight(&self) -> u16 {
        self.os2.us_weight_class
    }

    /// Check if the font is italic.
    pub fn italic(&self) -> bool {
        self.inner.head_table.is_italic()
    }

    /// Check if the font is bold.
    pub fn bold(&self) -> bool {
        self.inner.head_table.is_bold()
    }

    /// Get the weight axis range of the font.
    pub fn weight_axis(&self) -> Option<(Fixed, Fixed)> {
        self.axis(tag::WGHT)
    }

    /// Check if the font has an italic axis.
    pub fn has_italic_axis(&self) -> bool {
        self.axis(tag::ITAL).is_some()
    }

    /// Check if the font contains a specific character.
    pub fn has_char(&mut self, ch: char) -> bool {
        self.glyph_index(ch).is_some()
    }

    /// Create a subset of the font containing only the specified characters.
    pub fn subset<C>(&mut self, chars: C) -> Result<Vec<u8>>
    where
        C: IntoIterator<Item = char>,
    {
        let provider = &self.inner.font_table_provider;
        if color::is_color(provider) {
            return color::subset(provider, chars);
        }
        if self.inner.font_table_provider.has_table(tag::FVAR)
            && self.inner.font_table_provider.has_table(tag::GLYF)
        {
            let mappings = chars
                .into_iter()
                .filter_map(|ch| self.glyph_index(ch).map(|gid| (ch, gid)))
                .collect::<Vec<_>>();
            return variable::subset(&self.inner.font_table_provider, &mappings);
        }

        let mut glyphs = std::collections::BTreeSet::new();
        glyphs.insert(0);

        for ch in chars {
            if let Some(index) = self.glyph_index(ch) {
                glyphs.insert(index);
            }
        }

        let glyphs = glyphs.into_iter().collect::<Vec<_>>();

        Ok(subset(
            &self.inner.font_table_provider,
            &glyphs,
            &SubsetProfile::Minimal,
            CmapTarget::Unrestricted,
        )?)
    }

    /// Get the units per em value of the font.
    fn em(&self) -> u16 {
        self.inner.head_table.units_per_em
    }

    /// Get the range of a specific axis in the font.
    fn axis(&self, tag: u32) -> Option<(Fixed, Fixed)> {
        self.inner
            .variation_axes()
            .ok()?
            .into_iter()
            .find(|rec| rec.axis_tag == tag)
            .map(|rec| (rec.min_value, rec.max_value))
    }

    /// Get the glyph index for a specific character.
    fn glyph_index(&mut self, ch: char) -> Option<u16> {
        let index = self
            .inner
            .lookup_glyph_index(ch, MatchingPresentation::NotRequired, None)
            .0;
        if index == 0 { None } else { Some(index) }
    }
}

/// Converts WOFF containers to the equivalent SFNT font tables.
pub(crate) fn sfnt(bytes: Vec<u8>) -> anyhow::Result<Vec<u8>> {
    if !bytes.starts_with(b"wOF2") && !bytes.starts_with(b"wOFF") {
        return Ok(bytes);
    }
    let data = ReadScope::new(&bytes).read::<FontData>()?;
    let provider = data.table_provider(0)?;
    decoded_sfnt(&provider)
}

fn decoded_sfnt(provider: &impl FontTableProvider) -> Result<Vec<u8>> {
    let mut builder = write_fonts::FontBuilder::new();
    for tag in provider
        .table_tags()
        .context("missing font table directory")?
    {
        let table = provider
            .table_data(tag)?
            .context("missing font table data")?;
        builder.add_raw(write_fonts::types::Tag::new(&tag.to_be_bytes()), table);
    }
    Ok(builder.build())
}

#[cfg(test)]
mod tests;
