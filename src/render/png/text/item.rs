use std::ops::Range;

use harfrust::{Direction, Script, Tag};
use unicode_bidi::{BidiInfo, Level};
use unicode_script::{Script as UnicodeScript, UnicodeScript as _};
use unicode_segmentation::UnicodeSegmentation;

pub(super) struct Item {
    pub(super) bytes: Range<usize>,
    pub(super) level: Level,
    script: Option<UnicodeScript>,
}

impl Item {
    pub(super) fn direction(&self) -> Direction {
        if self.level.is_rtl() {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        }
    }

    pub(super) fn script(&self) -> Option<Script> {
        self.script.and_then(|script| {
            Script::from_iso15924_tag(Tag::new(&script.as_iso15924_tag().to_be_bytes()))
        })
    }
}

pub(super) fn visual_items(text: &str) -> Vec<Item> {
    let bidi = BidiInfo::new(text, Some(Level::ltr()));
    let mut result = Vec::new();
    for paragraph in &bidi.paragraphs {
        let levels = bidi.reordered_levels(paragraph, paragraph.range.clone());
        let mut logical: Vec<Item> = Vec::new();
        for (offset, grapheme) in text[paragraph.range.clone()].grapheme_indices(true) {
            let start = paragraph.range.start + offset;
            let end = start + grapheme.len();
            let level = levels[start];
            let script = grapheme.chars().map(|ch| ch.script()).find(|script| {
                !matches!(
                    script,
                    UnicodeScript::Common | UnicodeScript::Inherited | UnicodeScript::Unknown
                )
            });
            if let Some(previous) = logical.last_mut()
                && previous.level == level
                && (script.is_none() || previous.script.is_none() || previous.script == script)
            {
                previous.bytes.end = end;
                previous.script = previous.script.or(script);
            } else {
                logical.push(Item {
                    bytes: start..end,
                    level,
                    script,
                });
            }
        }
        let item_levels: Vec<_> = logical.iter().map(|item| item.level).collect();
        for index in BidiInfo::reorder_visual(&item_levels) {
            let item = &logical[index];
            result.push(Item {
                bytes: item.bytes.clone(),
                level: item.level,
                script: item.script,
            });
        }
    }
    result
}
