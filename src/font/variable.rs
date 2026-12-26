use allsorts::tables::FontTableProvider;
use anyhow::Context;
use sigilbuzz::{Blob, Face};
use sigilbuzz_subset::{SubsetInput, subset as subset_font};
use write_fonts::{
    FontBuilder,
    tables::cmap::Cmap,
    types::{GlyphId, Tag},
};

use super::Result;

pub(super) fn subset(
    provider: &impl FontTableProvider,
    mappings: &[(char, u16)],
) -> Result<Vec<u8>> {
    // Rebuild an SFNT from the decoded face so WOFF, WOFF2 and collections
    // use the same subsetter. Normalize the selected character mappings to
    // Unicode using the same glyph lookup as font preparation.
    let unicode_mappings = mappings
        .iter()
        .map(|&(ch, gid)| (ch, GlyphId::from(u32::from(gid))));
    let cmap = Cmap::from_mappings(unicode_mappings)?;
    let mut builder = FontBuilder::new();
    builder.add_table(&cmap)?;
    for tag in [
        b"head", b"hhea", b"hmtx", b"maxp", b"name", b"OS/2", b"post", b"glyf", b"loca", b"fvar",
        b"gvar", b"avar", b"HVAR", b"STAT", b"vhea", b"vmtx", b"VVAR",
    ] {
        if let Some(data) = provider.table_data(u32::from_be_bytes(*tag))? {
            builder.add_raw(Tag::new(tag), data);
        }
    }

    let data = Blob::from_vec(builder.build());
    let face = Face::parse(&data, 0).context("read decoded variable font")?;
    let input = SubsetInput {
        gids: mappings.iter().map(|&(_, gid)| gid).collect(),
        retain_layout: false,
        ..SubsetInput::default()
    };
    Ok(subset_font(&face, &input)
        .context("subset variable font")?
        .bytes)
}
