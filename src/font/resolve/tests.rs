use super::*;
use std::{collections::HashSet, rc::Rc};

#[test]
fn matches_overlapping_font_weight_ranges() {
    let rank = |requested, candidate| weight_rank(FontWeight::Fixed(requested), candidate);
    assert_eq!(rank(400, FontWeight::Variable(300, 600)), (0, 0));
    assert!(rank(700, FontWeight::Fixed(600)) < rank(700, FontWeight::Normal));
    assert!(rank(600, FontWeight::Bold) < rank(600, FontWeight::Normal));
    assert!(rank(450, FontWeight::Fixed(500)) < rank(450, FontWeight::Normal));
    assert!(rank(400, FontWeight::Normal) < rank(400, FontWeight::Bold));
}

#[test]
fn configured_fallbacks_expand_without_reordering_explicit_families() {
    use crate::config::{FontFace, FontFaceFallback};

    let face = |family: &str, fallback: &str| FontFace {
        family: family.into(),
        files: Vec::new(),
        fallback: Some(FontFaceFallback {
            family: fallback.into(),
            files: Vec::new(),
        }),
    };
    let fonts = [
        face("Primary", "Symbols"),
        face("Symbols", "Intermediate"),
        face("Intermediate", "Symbols"),
        face("Primary", "Explicit"),
        face("Explicit", "CJK"),
    ];
    let stack = family_stack(
        &["Primary".into(), "Second".into(), "Explicit".into()],
        &fonts,
    );
    assert_eq!(
        stack,
        [
            "Primary",
            "Symbols",
            "Intermediate",
            "Second",
            "Explicit",
            "CJK"
        ]
    );
}

#[test]
fn layout_matches_family_before_weight() {
    use crate::font::{FontMetrics, FontWeights};

    let face = |family: &str, weight, chars| FontFace {
        family: family.into(),
        weight,
        style: None,
        url: String::new(),
        format: None,
        chars: Rc::new(chars),
        unicode_range: None,
        metrics_match: true,
    };
    let fonts = FontOptions {
        family: vec!["Primary".into(), "Fallback".into()],
        size: 12.0,
        metrics: FontMetrics {
            width: 0.6,
            ascender: 0.8,
            descender: -0.2,
        },
        faces: vec![
            face("Fallback", FontWeight::Bold, HashSet::from(['A', '界'])),
            face("Primary", FontWeight::Normal, HashSet::from(['A'])),
            face("Title", FontWeight::Bold, HashSet::from(['Z'])),
        ],
        weights: FontWeights::default(),
    };
    let select = |ch| find_matching_font(ch, FontWeight::Bold, FontStyle::Normal, &fonts);
    assert_eq!(select('A'), Some(1));
    assert_eq!(select('界'), Some(0));
    assert_eq!(select('Z'), None);
}
