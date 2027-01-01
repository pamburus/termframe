use allsorts::{tables::FontTableProvider, tag};
use anyhow::Context;
use fontcull_klippa::{Plan, SubsetFlags, subset_font};
use fontcull_read_fonts::{FontRef, TableProvider, collections::IntSet, types::Tag};

use super::{Result, decoded_sfnt};

const COLOR_TABLES: [u32; 6] = [
    tag::COLR,
    tag::CPAL,
    tag::CBDT,
    tag::CBLC,
    tag::SBIX,
    tag::SVG,
];

pub(super) fn is_color(provider: &impl FontTableProvider) -> bool {
    COLOR_TABLES.iter().any(|&tag| provider.has_table(tag))
}

pub(super) fn subset(
    provider: &impl FontTableProvider,
    chars: impl IntoIterator<Item = char>,
) -> Result<Vec<u8>> {
    let data = decoded_sfnt(provider)?;
    let font = FontRef::new(&data)?;
    let mut unicodes: IntSet<u32> = chars.into_iter().map(u32::from).collect();
    // Klippa passes through unknown tables without remapping glyph IDs.
    // Keep unsupported faces intact, including mixed outline/bitmap formats.
    if unicodes.is_empty()
        || [
            tag::CFF,
            tag::CFF2,
            tag::SVG,
            tag::SBIX,
            tag::FVAR,
            tag::MORX,
            tag::MORT,
        ]
        .iter()
        .any(|&tag| provider.has_table(tag))
        || !supported_strikes(&font)?
    {
        return Ok(data);
    }
    // Presentation selectors need not have standalone glyphs in the cmap.
    unicodes.extend([0xfe0e, 0xfe0f]);
    // Horizontal SVG needs no vertical metrics. Klippa would copy vmtx
    // verbatim despite glyph renumbering.
    let mut drop_tables = IntSet::all();
    drop_tables.remove_all(
        [
            b"head", b"hhea", b"hmtx", b"maxp", b"name", b"OS/2", b"post", b"glyf", b"loca",
            b"cmap", b"COLR", b"CPAL", b"CBLC", b"CBDT", b"GDEF", b"GSUB", b"GPOS", b"cvt ",
            b"fpgm", b"prep", b"gasp",
        ]
        .map(Tag::new),
    );
    // Keep every script and feature so GSUB closure includes emoji ligatures.
    let plan = Plan::new(
        &IntSet::empty(),
        &unicodes,
        &font,
        SubsetFlags::default(),
        &drop_tables,
        &IntSet::all(),
        &IntSet::all(),
        &IntSet::all(),
        &IntSet::all(),
    );
    let bytes = subset_font(&font, &plan).context("subset color font")?;
    let result = FontRef::new(&bytes)?;
    for tag in COLOR_TABLES {
        if provider.has_table(tag) && result.data_for_tag(Tag::new(&tag.to_be_bytes())).is_none() {
            log::warn!("Embedding full font because subsetting dropped color data");
            return Ok(data);
        }
    }
    Ok(bytes)
}

// Klippa rewrites index formats 1 and 3 but copies image bytes verbatim.
// PNG payloads have no component glyph IDs that need remapping.
fn supported_strikes(font: &FontRef) -> Result<bool> {
    if font.data_for_tag(Tag::new(b"CBLC")).is_some() {
        let cblc = font.cblc()?;
        for size in cblc.bitmap_sizes() {
            let list = size.index_subtable_list(cblc.offset_data())?;
            for record in list.index_subtable_records() {
                let index = record.index_subtable(list.offset_data())?;
                if !matches!(index.index_format(), 1 | 3)
                    || !matches!(index.image_format(), 17..=19)
                {
                    return Ok(false);
                }
            }
        }
    }
    Ok(true)
}
