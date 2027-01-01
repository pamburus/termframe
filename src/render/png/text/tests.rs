use super::*;

const FIXTURE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/test/input/fonts/TestVariable.woff2"
));

#[test]
fn glyph_edge_contrast_keeps_partial_coverage() {
    assert_eq!(sharpen_coverage(0), 0);
    assert_eq!(sharpen_coverage(255), 255);
    assert!((1..64).contains(&sharpen_coverage(64)));
    assert!((193..255).contains(&sharpen_coverage(192)));
    assert_eq!(sharpen_coverage(128), 128);
}

#[test]
fn expanded_outline_applies_translucent_text_color_once() {
    let mut pixmap = Pixmap::new(10, 10).unwrap();
    let path = PathBuilder::from_rect(Rect::from_xywh(2.5, 2.5, 4.0, 4.0).unwrap());
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(255, 0, 0, 128));

    draw_expanded_outline(&mut pixmap, &path, &paint, Transform::identity(), 2.0).unwrap();

    assert_eq!(pixmap.pixel(4, 4).unwrap().alpha(), 128);
    assert!(pixmap.pixel(1, 4).unwrap().alpha() > 0);
    assert_eq!(pixmap.pixel(0, 4).unwrap().alpha(), 0);
    assert!(pixmap.pixels().iter().all(|pixel| pixel.alpha() <= 128));
}

#[test]
fn configured_faces_follow_family_order_then_weight_for_title_only_glyphs() {
    use crate::render::{FontFace, FontMetrics, FontWeights};
    use std::collections::HashSet;

    let face = |family: &str, weight: FontWeight| FontFace {
        family: family.into(),
        weight,
        style: Some(FontStyle::Normal),
        url: String::new(),
        format: None,
        chars: Rc::new(HashSet::<char>::new()),
        unicode_range: None,
        metrics_match: true,
    };
    let mut options = FontOptions {
        family: vec!["Terminal".into()],
        size: 12.0,
        metrics: FontMetrics {
            width: 0.6,
            ascender: 0.8,
            descender: -0.2,
        },
        faces: vec![
            face("Title", FontWeight::Fixed(700)),
            face("Title", FontWeight::Normal),
            face("Terminal", FontWeight::Fixed(700)),
        ],
        weights: FontWeights::default(),
    };
    options.faces[0].unicode_range = Some("U+41".to_owned().try_into().unwrap());
    let fonts = Fonts::new(&options, vec![FIXTURE.to_vec(); options.faces.len()]).unwrap();
    let mut style = Style::default();
    let families = ["Title".into(), "Terminal".into()];
    style.font_families = Some(&families);
    style.weight = 700;
    let selected = fonts.select("A", style).unwrap();
    assert!(Rc::ptr_eq(&selected, &fonts.faces[0]));

    options.faces[0].unicode_range = Some("U+51".to_owned().try_into().unwrap());
    let fonts = Fonts::new(&options, vec![FIXTURE.to_vec(); options.faces.len()]).unwrap();
    assert!(Rc::ptr_eq(
        &fonts.select("A", style).unwrap(),
        &fonts.faces[1]
    ));

    options.faces.truncate(1);
    let fonts = Fonts::new(&options, vec![FIXTURE.to_vec()]).unwrap();
    fonts.system.set(fontdb::Database::new());
    assert!(fonts.select("A", style).is_none());
}

#[test]
fn bitmap_glyph_preserves_premultiplication_and_tints_masks() {
    use skrifa::bitmap::MaskData;
    let glyph = |data| BitmapGlyph {
        data,
        bearing_x: 0.0,
        bearing_y: 0.0,
        inner_bearing_x: 0.0,
        inner_bearing_y: 0.0,
        ppem_x: 1.0,
        ppem_y: 1.0,
        advance: None,
        width: 1,
        height: 1,
        placement_origin: Origin::TopLeft,
    };
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(255, 0, 0, 128));
    let (bgra, opacity) =
        bitmap_image(&glyph(BitmapData::Bgra(&[64, 32, 16, 128])), &paint, 0.5).unwrap();
    assert_eq!(opacity, 0.5);
    assert_eq!(bgra.data(), &[16, 32, 64, 128]);
    let (mask, opacity) = bitmap_image(
        &glyph(BitmapData::Mask(MaskData {
            bpp: 8,
            is_packed: false,
            data: &[128],
        })),
        &paint,
        0.5,
    )
    .unwrap();
    assert_eq!(opacity, 1.0);
    assert_eq!(mask.data(), &[64, 0, 0, 64]);
    assert!(bitmap_image(&glyph(BitmapData::Bgra(&[1])), &paint, 1.0).is_err());
    let bad_mask = BitmapData::Mask(MaskData {
        bpp: 8,
        is_packed: false,
        data: &[],
    });
    assert!(bitmap_image(&glyph(bad_mask), &paint, 1.0).is_err());
}

#[test]
fn bitmap_placement_combines_font_and_strike_bearings() {
    let bitmap = BitmapGlyph {
        data: BitmapData::Bgra(&[]),
        bearing_x: 100.0,
        bearing_y: -200.0,
        inner_bearing_x: 2.0,
        inner_bearing_y: -3.0,
        ppem_x: 20.0,
        ppem_y: 20.0,
        advance: None,
        width: 8,
        height: 10,
        placement_origin: Origin::BottomLeft,
    };
    assert_eq!(
        bitmap_transform(&bitmap, 20.0, 1000),
        Transform::from_translate(4.0, -3.0)
    );
    let bitmap = BitmapGlyph {
        placement_origin: Origin::TopLeft,
        ..bitmap
    };
    assert_eq!(
        bitmap_transform(&bitmap, 20.0, 1000),
        Transform::from_translate(4.0, 7.0)
    );
}

#[test]
fn shaped_glyph_has_crisp_stems_and_antialiased_edges_at_double_scale() {
    let face = Rc::new(Face::new(sfnt(FIXTURE.to_vec()).unwrap(), 0).unwrap());
    let mut style = Style::default();
    style.font_size = 12.0;
    style.transform = Transform::from_scale(2.0, 2.0);
    let run = face
        .shape(
            shaping_buffer("A", 0..1),
            style,
            0.0,
            Direction::LeftToRight,
            None,
        )
        .unwrap();
    let mut pixmap = Pixmap::new(48, 48).unwrap();
    run.draw(&mut pixmap, 4.0, 16.0, 0.0, 0).unwrap();
    let (solid, edge) = pixmap.pixels().iter().fold((0, 0), |(solid, edge), pixel| {
        (
            solid + usize::from(pixel.alpha() == 255),
            edge + usize::from((1..255).contains(&pixel.alpha())),
        )
    });
    let mass: u32 = pixmap.pixels().iter().map(|p| u32::from(p.alpha())).sum();
    assert!(
        solid > 60 && edge > 45,
        "unexpected glyph coverage: {solid} solid, {edge} partial"
    );
    // The fixture has an alpha mass of 24,183 at 2×. The unsharpened
    // raster has 24,233, and omitting stroke expansion drops to 20,601.
    assert!(
        (24_163..=24_203).contains(&mass),
        "unexpected alpha mass: {mass}"
    );
}

fn no_fonts() -> FontOptions {
    use crate::render::{FontMetrics, FontWeights};
    FontOptions {
        family: vec![],
        size: 12.0,
        metrics: FontMetrics {
            width: 0.6,
            ascender: 0.8,
            descender: -0.2,
        },
        faces: vec![],
        weights: FontWeights::default(),
    }
}

#[test]
fn system_font_matching_uses_generic_names_and_caches_the_face() {
    let options = no_fonts();
    let fonts = Fonts::new(&options, Vec::new()).unwrap();
    let mut database = fontdb::Database::new();
    let name = "Fixture Mono";
    database.push_face_info(fontdb::FaceInfo {
        id: fontdb::ID::dummy(),
        source: fontdb::Source::Binary(Arc::new(sfnt(FIXTURE.to_vec()).unwrap())),
        index: 0,
        families: vec![(name.into(), fontdb::Language::English_UnitedStates)],
        post_script_name: "FixtureMono".into(),
        style: fontdb::Style::Normal,
        weight: fontdb::Weight::NORMAL,
        stretch: fontdb::Stretch::Normal,
        monospaced: true,
    });
    let fixture = database.faces().next().unwrap().clone();
    let bytes = sfnt(FIXTURE.to_vec()).unwrap();
    let glyph = FontRef::new(&bytes).unwrap().charmap().map('A').unwrap();
    let cmap = write_fonts::tables::cmap::Cmap::from_mappings([('Q', glyph)]).unwrap();
    let cmap = write_fonts::dump_table(&cmap).unwrap();
    let bold_cmap = write_fonts::tables::cmap::Cmap::from_mappings([('B', glyph)]).unwrap();
    let bold_cmap = write_fonts::dump_table(&bold_cmap).unwrap();
    database.push_face_info(fontdb::FaceInfo {
        source: fontdb::Source::Binary(Arc::new(font_with_tables(&[(*b"cmap", bold_cmap)]))),
        weight: fontdb::Weight::BOLD,
        ..fixture.clone()
    });
    database.push_face_info(fontdb::FaceInfo {
        source: fontdb::Source::Binary(Arc::new(font_with_tables(&[(*b"cmap", cmap)]))),
        families: vec![(
            "Helvetica Neue".into(),
            fontdb::Language::English_UnitedStates,
        )],
        ..fixture
    });
    database.set_sans_serif_family(name);
    database.set_serif_family(name);
    database.set_monospace_family(name);
    fonts.system.set(database);
    let mut style = Style::default();
    style.italic = true;
    let direct = fonts.system_face(name, "A", style).unwrap();
    for family in ["system-ui", "monospace", "sans-serif", "serif"] {
        let instance = fonts.system_face(family, "A", style).unwrap();
        let uppercase = fonts
            .system_face(&family.to_ascii_uppercase(), "A", style)
            .unwrap();
        assert!(Rc::ptr_eq(&instance, &uppercase));
        assert!(Rc::ptr_eq(&direct, &instance));
    }
    let families = [name.into()];
    let mut normal = Style::default();
    normal.font_families = Some(&families);
    assert!(Rc::ptr_eq(&fonts.select("A", normal).unwrap(), &direct));
    let mut text = svgkit::node::element::Element::new("text");
    text.assign("y", "20");
    text.append(svgkit::node::Text::new("B"));
    let mut pixels = Pixmap::new(40, 32).unwrap();
    fonts.draw(&mut pixels, &text, normal).unwrap();
    assert!(pixels.pixels().iter().any(|pixel| pixel.alpha() > 0));
    let first = fonts.system_face("Helvetica Neue", "Q", style).unwrap();
    for family in ["system-ui", "-apple-system", "BlinkMacSystemFont"] {
        let preferred = fonts.system_face(family, "Q", style).unwrap();
        assert!(Rc::ptr_eq(&preferred, &first));
    }
    let families = ["not installed".into()];
    style.font_families = Some(&families);
    assert!(fonts.select("A", style).is_none());
    assert!(fonts.select("\u{10ffff}", style).is_none());
    assert!(direct.supports("A\u{fe0f}", 12.0));
}

#[test]
fn inline_cell_width_and_opacity_apply_once_to_the_decorated_span() {
    use svgkit::node::{Text, element::Element};
    let mut options = no_fonts();
    options.family.push("Fixture".into());
    options.faces.push(crate::render::FontFace {
        family: "Fixture".into(),
        weight: FontWeight::Normal,
        style: None,
        url: String::new(),
        format: None,
        chars: Rc::new(HashSet::from(['A'])),
        unicode_range: None,
        metrics_match: true,
    });
    let fonts = Fonts::new(&options, vec![FIXTURE.to_vec()]).unwrap();
    fonts.system.set(fontdb::Database::new());
    let inline = |width, opacity| {
        let mut text = Element::new("text");
        text.assign("y", 24);
        let mut span = Element::new("tspan");
        span.assign("textLength", width);
        span.assign("opacity", opacity);
        span.assign("text-decoration", "line-through");
        span.append(Text::new("A"));
        text.append(span);
        text.append(Text::new("A"));
        let mut image = Pixmap::new(96, 48).unwrap();
        fonts.draw(&mut image, &text, Style::default()).unwrap();
        image
    };
    let faint = inline(32, 0.5);
    let opaque = inline(32, 1.0);
    assert_eq!(
        pixel_bounds(&inline(48, 1.0)).2,
        pixel_bounds(&opaque).2 + 16
    );
    for y in 0..48 {
        for x in 0..96 {
            let alpha = opaque.pixel(x, y).unwrap().alpha();
            let expected = if x < 32 { alpha / 2 } else { alpha };
            assert!(
                faint.pixel(x, y).unwrap().alpha().abs_diff(expected) <= 1,
                "{x},{y}"
            );
        }
    }
}

#[test]
fn anchored_direct_text_and_empty_spans_respect_fallback() {
    use svgkit::node::{Text, element::Element};
    let options = no_fonts();
    let fonts = Fonts::new(&options, Vec::new()).unwrap();
    fonts.system.set(fontdb::Database::new());
    let mut target = Pixmap::new(64, 48).unwrap();
    let mut unavailable = Element::new("text");
    unavailable.append(Text::new("🫥"));
    fonts
        .draw(&mut target, &unavailable, Style::default())
        .unwrap();
    assert!(target.pixels().iter().all(|pixel| pixel.alpha() == 0));

    let mut configured = no_fonts();
    configured.family.push("Fixture".into());
    configured.faces.push(crate::render::FontFace {
        family: "Fixture".into(),
        weight: FontWeight::Normal,
        style: None,
        url: String::new(),
        format: None,
        chars: Rc::new(std::collections::HashSet::<char>::new()),
        unicode_range: None,
        metrics_match: true,
    });
    let fonts = Fonts::new(&configured, vec![FIXTURE.to_vec()]).unwrap();
    fonts.system.set(fontdb::Database::new());
    let mixed = fonts.split("A\u{10ffff}A", Style::default());
    assert_eq!(
        mixed.len(),
        1,
        "unsupported glyph uses the same face's replacement"
    );
    let mut options = options;
    options.family.push("sans-serif".into());
    let split_fonts = Fonts::new(&options, Vec::new()).unwrap();
    let mut fallback = fontdb::Database::new();
    fallback.push_face_info(fontdb::FaceInfo {
        id: fontdb::ID::dummy(),
        source: fontdb::Source::Binary(Arc::new(sfnt(FIXTURE.to_vec()).unwrap())),
        index: 0,
        families: vec![("Fixture".into(), fontdb::Language::English_UnitedStates)],
        post_script_name: "Fixture".into(),
        style: fontdb::Style::Normal,
        weight: fontdb::Weight::NORMAL,
        stretch: fontdb::Stretch::Normal,
        monospaced: true,
    });
    fallback.set_sans_serif_family("Fixture");
    split_fonts.system.set(fallback);
    let mixed = split_fonts.split("A\u{10ffff}A", Style::default());
    assert_eq!(mixed.len(), 3);
    assert!(mixed[0].0.is_some() && mixed[1].0.is_none() && mixed[2].0.is_some());
    let after_gap = |length| {
        let mut text = Element::new("text");
        text.assign("y", 16);
        text.assign("textLength", length);
        text.append(Text::new("\u{10ffff}A"));
        let mut image = Pixmap::new(96, 48).unwrap();
        split_fonts
            .draw(&mut image, &text, Style::default())
            .unwrap();
        pixel_bounds(&image).0
    };
    assert_eq!(after_gap(24) + 16, after_gap(40));
    let text_bounds = |anchor, baseline, content, text_length| {
        let mut text = Element::new("text");
        text.assign("text-anchor", anchor);
        text.assign("dominant-baseline", baseline);
        text.assign("x", 32);
        text.assign("y", 16);
        text.assign("textLength", text_length);
        text.append(Text::new(content));
        let mut image = Pixmap::new(96, 48).unwrap();
        fonts.draw(&mut image, &text, Style::default()).unwrap();
        pixel_bounds(&image)
    };
    // One span can contain multiple script items. Its width constraint
    // applies to the line, never independently to each script fragment.
    let mixed = text_bounds("start", "auto", "AبA", 32);
    let wider = text_bounds("start", "auto", "AبA", 48);
    assert_eq!(wider.2, mixed.2 + 16);
    let start = text_bounds("start", "auto", "A & <Q>", 24);
    let middle = text_bounds("middle", "auto", "A & <Q>", 24);
    let end = text_bounds("end", "auto", "A & <Q>", 24);
    assert_eq!(middle.0 + 12, start.0);
    assert_eq!(end.0 + 24, start.0);
    let central = text_bounds("middle", "central", "A & <Q>", 24);
    assert!(central.1 > middle.1);
    let short = text_bounds("start", "auto", "AA", 24);
    let long = text_bounds("start", "auto", "AA", 40);
    assert_eq!(short.0, long.0);
    assert_eq!(short.2 + 16, long.2);

    let mut solid = Vec::new();
    for decoration in ["solid", "double", "dashed", "dotted", "wavy"] {
        let mut text = Element::new("text");
        text.assign("text-anchor", "end");
        text.assign("x", 40);
        text.assign("y", 16);
        let mut span = Element::new("tspan");
        span.assign("text-decoration", "underline");
        span.assign("text-decoration-style", decoration);
        span.assign("text-decoration-color", "red");
        span.append(Text::new("AAA"));
        span.append(Element::new("g"));
        text.append(span);

        target.fill(Color::TRANSPARENT);
        fonts.draw(&mut target, &text, Style::default()).unwrap();
        assert!(
            target
                .pixels()
                .iter()
                .any(|pixel| pixel.red() > 32 && pixel.blue() == 0)
        );
        if decoration == "solid" {
            solid = target.data().to_vec();
        } else {
            assert_ne!(target.data(), solid, "{decoration}");
        }
    }
    let mut invisible = Style::default();
    invisible.fill = None;
    let run = fonts.faces[0]
        .shape(
            shaping_buffer("A", 0..1),
            invisible,
            0.0,
            Direction::LeftToRight,
            None,
        )
        .unwrap();
    target.fill(Color::TRANSPARENT);
    run.draw(&mut target, 0.0, 0.0, 0.0, 0).unwrap();
    assert!(target.pixels().iter().all(|pixel| pixel.alpha() == 0));
}

fn font_with_tables(tables: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let baseline = sfnt(FIXTURE.to_vec()).unwrap();
    let sfnt = sfnt(baseline.clone()).unwrap();
    assert_eq!(sfnt, baseline);
    let font = FontRef::new(&sfnt).unwrap();
    let mut builder = write_fonts::FontBuilder::new();
    for record in font.table_directory().table_records() {
        builder.add_raw(
            record.tag(),
            font.table_data(record.tag()).unwrap().as_bytes(),
        );
    }
    for (tag, bytes) in tables {
        builder.add_raw(harfrust::Tag::new(tag), bytes.as_slice());
    }
    builder.build()
}

#[test]
fn shaped_color_glyph_renders_palette_and_foreground_layers() {
    let base = sfnt(FIXTURE.to_vec()).unwrap();
    let font = FontRef::new(&base).unwrap();
    let glyph = font.charmap().map('A').unwrap().to_u32() as u16;
    // One base glyph referencing two layers. The first is red, the second uses currentColor.
    let mut colr = vec![0, 0, 0, 1, 0, 0, 0, 14, 0, 0, 0, 20, 0, 2];
    colr.extend(glyph.to_be_bytes());
    colr.extend([0, 0, 0, 2]);
    for palette_index in [0u16, 0xffff] {
        colr.extend(glyph.to_be_bytes());
        colr.extend(palette_index.to_be_bytes());
    }
    let color_only = Face::new(
        font_with_tables(&[(*b"COLR", colr.clone()), (*b"loca", vec![])]),
        0,
    )
    .unwrap();
    assert!(color_only.supports("A", 12.0));
    assert!(!color_only.supports("Q", 12.0));
    let cpal = vec![0, 0, 0, 1, 0, 1, 0, 1, 0, 0, 0, 14, 0, 0, 0, 0, 255, 255];
    let face =
        Rc::new(Face::new(font_with_tables(&[(*b"COLR", colr), (*b"CPAL", cpal)]), 0).unwrap());
    let mut style = Style::default();
    style.fill_opacity = 0.5;
    style.fill = Some(Brush::Solid(Color::from_rgba8(0, 0, 255, 128)));
    let run = face
        .shape(
            shaping_buffer("A", 0..1),
            style,
            0.0,
            Direction::LeftToRight,
            None,
        )
        .unwrap();
    let mut image = Pixmap::new(24, 24).unwrap();
    run.draw(&mut image, 4.0, 14.0, 0.0, 0).unwrap();
    // Half-opacity red under quarter-opacity blue gives 5/8 alpha.
    let pixel = image
        .pixels()
        .iter()
        .max_by_key(|pixel| pixel.alpha())
        .unwrap();
    assert!(pixel.alpha().abs_diff(160) <= 1);
    assert!(pixel.red().abs_diff(96) <= 1 && pixel.blue().abs_diff(64) <= 1);
}

#[test]
fn shaped_bitmap_glyph_uses_its_png_strike_at_the_baseline() {
    let base = sfnt(FIXTURE.to_vec()).unwrap();
    let font = FontRef::new(&base).unwrap();
    let glyph = font.charmap().map('A').unwrap().to_u32() as usize;
    let glyphs = usize::from(font.maxp().unwrap().num_glyphs());
    let strike = |ppem: u16, color: Color| {
        let mut bitmap = Pixmap::new(u32::from(ppem / 3), u32::from(ppem / 3)).unwrap();
        bitmap.fill(color);
        let mut record = vec![0, 0, 0, 0, b'p', b'n', b'g', b' '];
        record.extend(bitmap.encode_png().unwrap());

        let mut strike = ppem.to_be_bytes().to_vec();
        strike.extend(72u16.to_be_bytes());
        let offset = 4 + (glyphs + 1) * 4;
        for index in 0..=glyphs {
            let offset = if index > glyph {
                offset + record.len()
            } else {
                offset
            };
            strike.extend((offset as u32).to_be_bytes());
        }
        strike.extend(record);
        strike
    };
    let small = strike(12, Color::from_rgba8(0, 255, 0, 255));
    let big = strike(24, Color::from_rgba8(255, 0, 0, 255));
    let mut sbix = vec![0, 1, 0, 1, 0, 0, 0, 2, 0, 0, 0, 16];
    sbix.extend((16 + small.len() as u32).to_be_bytes());
    sbix.extend(small);
    sbix.extend(big);
    let face =
        Rc::new(Face::new(font_with_tables(&[(*b"sbix", sbix), (*b"loca", vec![])]), 0).unwrap());
    assert!(face.supports("A", 12.0));
    let mut style = Style::default();
    style.font_size = 12.0;
    let run = face
        .shape(
            shaping_buffer("A", 0..1),
            style,
            0.0,
            Direction::LeftToRight,
            None,
        )
        .unwrap();
    let mut image = Pixmap::new(24, 24).unwrap();
    run.draw(&mut image, 4.0, 14.0, 0.0, 0).unwrap();
    assert!(
        image
            .pixels()
            .iter()
            .any(|pixel| pixel.green() == 255 && pixel.red() == 0)
    );
    assert_eq!(pixel_bounds(&image), (4, 10, 7, 13));
    style.fill_opacity = 0.5;
    style.transform = Transform::from_scale(2.0, 2.0);
    let run = face
        .shape(
            shaping_buffer("A", 0..1),
            style,
            0.0,
            Direction::LeftToRight,
            None,
        )
        .unwrap();
    let mut image = Pixmap::new(48, 48).unwrap();
    run.draw(&mut image, 4.0, 14.0, 0.0, 0).unwrap();
    assert!(
        image
            .pixels()
            .iter()
            .any(|p| p.red().abs_diff(128) <= 1 && p.green() == 0)
    );
    assert!(image.pixels().iter().all(|p| p.green() == 0));
    assert_eq!(pixel_bounds(&image), (8, 20, 15, 27));
}

#[test]
fn malformed_font_and_offscreen_geometry_are_handled() {
    use crate::render::FontFace;
    let mut options = no_fonts();
    options.faces.push(FontFace {
        family: "Bad Fixture".into(),
        weight: FontWeight::Normal,
        style: None,
        url: String::new(),
        format: None,
        chars: Rc::new(std::collections::HashSet::<char>::new()),
        unicode_range: None,
        metrics_match: true,
    });
    let Err(error) = Fonts::new(&options, vec![b"not a font".to_vec()]) else {
        panic!("invalid font accepted")
    };
    assert_eq!(error.to_string(), "unsupported raster font Bad Fixture");

    let mut pen = Pen(PathBuilder::new());
    pen.move_to(100.0, 100.0);
    pen.curve_to(102.0, 106.0, 104.0, 106.0, 106.0, 100.0);
    pen.close();
    let path = pen.0.finish().unwrap();
    assert_eq!(path.bounds().height(), 6.0);
    let mut image = Pixmap::new(24, 24).unwrap();
    draw_expanded_outline(
        &mut image,
        &path,
        &Paint::default(),
        Transform::identity(),
        1.0,
    )
    .unwrap();
    assert!(image.pixels().iter().all(|pixel| pixel.alpha() == 0));
}

#[test]
fn glyphs_without_outlines_and_invalid_decorations_leave_no_pixels() {
    let face = Face::new(font_with_tables(&[(*b"loca", vec![])]), 0).unwrap();
    let font = face.font_ref();
    let mut image = Pixmap::new(24, 24).unwrap();
    draw_outline(
        &mut image,
        &font.outline_glyphs(),
        font.charmap().map('A').unwrap(),
        DrawSettings::unhinted(Size::new(12.0), LocationRef::default()),
        &Paint::default(),
        Transform::identity(),
        0.4,
    )
    .unwrap();
    assert!(image.pixels().iter().all(|pixel| pixel.alpha() == 0));
    for underline in [Underline::Solid, Underline::Dashed] {
        Decoration {
            start: f32::NAN,
            width: 5.0,
            clusters: 0..2,
            strike: false,
            underline,
        }
        .draw(&mut image, &Paint::default(), Style::default(), (2.0, 10.0));
        assert!(image.pixels().iter().all(|pixel| pixel.alpha() == 0));
    }
}

#[test]
fn strikethrough_draws_above_the_baseline() {
    let node = svgkit::node::element::Element::new("tspan");
    let mut style = Style::default();
    style.font_size = 16.0;
    let render = |kind| {
        let mut image = Pixmap::new(24, 32).unwrap();
        Run::decoration(0.0, 16.0, 0..2, kind, &node, style)
            .unwrap()
            .draw(&mut image, 4.0, 16.0, 0.0, 0)
            .unwrap();
        (0..32)
            .filter(|&y| image.pixel(12, y).unwrap().alpha() > 0)
            .collect::<Vec<_>>()
    };
    let strike = render("line-through");
    let underline = render("underline");
    assert!(!strike.is_empty() && strike.iter().all(|&y| y < 16));
    assert!(!underline.is_empty() && underline.iter().all(|&y| y > 16));
}

#[test]
fn underline_patterns_have_distinct_pixel_geometry() {
    let mut style = Style::default();
    style.font_size = 16.0;
    style.transform = Transform::from_scale(2.0, 2.0);
    let render = |underline| {
        let mut image = Pixmap::new(64, 48).unwrap();
        Decoration {
            start: 0.0,
            width: 24.0,
            clusters: 0..2,
            strike: false,
            underline,
        }
        .draw(&mut image, &Paint::default(), style, (4.0, 10.0));
        image
    };
    let active = |image: &Pixmap, x, y| image.pixel(x, y).unwrap().alpha() > 0;
    let double = render(Underline::Double);
    let rows: Vec<_> = (0..48).filter(|&y| active(&double, 20, y)).collect();
    assert!(rows.iter().any(|&row| row < 23) && rows.iter().any(|&row| row > 25));
    assert!(rows.windows(2).any(|pair| pair[1] - pair[0] > 1));
    let longest_run = |image: &Pixmap| {
        let columns: Vec<_> = (8..56)
            .map(|x| (0..48).any(|y| active(image, x, y)))
            .collect();
        assert!(columns.iter().any(|&on| !on));
        columns.split(|&on| !on).map(<[bool]>::len).max().unwrap()
    };
    let dashed = longest_run(&render(Underline::Dashed));
    let dotted = longest_run(&render(Underline::Dotted));
    assert!(dashed >= 5 && dashed > dotted && dotted >= 2);
    let wavy = render(Underline::Wavy);
    let high = (0..48).find(|&y| active(&wavy, 20, y)).unwrap();
    let low = (0..48).find(|&y| active(&wavy, 28, y)).unwrap();
    assert!(high.abs_diff(low) >= 2);
}

#[test]
fn itemizes_mixed_scripts_in_visual_order_without_splitting_graphemes() {
    let text = "Build אב् مرحبا 123";
    let runs = item::visual_items(text);
    let fragments = runs
        .iter()
        .map(|run| (&text[run.bytes.clone()], run.direction()))
        .collect::<Vec<_>>();
    assert_eq!(fragments[0], ("Build ", Direction::LeftToRight));
    assert_eq!(fragments[1], ("123", Direction::LeftToRight));
    assert_eq!(fragments[2], ("مرحبا ", Direction::RightToLeft));
    assert_eq!(fragments[3], ("אב् ", Direction::RightToLeft));
    assert_ne!(runs[2].script(), runs[3].script());
}

#[test]
fn regular_face_synthesizes_bold_and_italic_when_axes_are_unavailable() {
    let static_font = font_with_tables(&[(*b"fvar", Vec::new())]);
    let regular = FontRef::new(&static_font).unwrap();
    let style = Style::default();
    let normal = FaceAppearance::new(&regular, style);
    let mut styled = style;
    styled.weight = 700;
    styled.italic = true;
    let fallback = FaceAppearance::new(&regular, styled);

    assert_eq!(normal.slant, 0.0);
    assert!(fallback.slant < 0.0);
    assert!(fallback.stroke_width > normal.stroke_width);

    let variable_font = sfnt(FIXTURE.to_vec()).unwrap();
    let variable = FontRef::new(&variable_font).unwrap();
    styled.italic = false;
    let bold = FaceAppearance::new(&variable, styled);
    assert_eq!(bold.stroke_width, normal.stroke_width);

    let face = Rc::new(Face::new(static_font, 0).unwrap());
    let render = |style| {
        let mut image = Pixmap::new(64, 64).unwrap();
        face.shape(
            shaping_buffer("A", 0..1),
            style,
            0.0,
            Direction::LeftToRight,
            None,
        )
        .unwrap()
        .draw(&mut image, 12.0, 40.0, 0.0, 0)
        .unwrap();
        image
    };
    let mut style = Style::default();
    style.font_size = 32.0;
    let normal = render(style);
    style.weight = 700;
    let bold = render(style);
    style.weight = 400;
    style.italic = true;
    let italic = render(style);
    let coverage = |image: &Pixmap| {
        image
            .pixels()
            .iter()
            .map(|pixel| u32::from(pixel.alpha()))
            .sum::<u32>()
    };
    let left_edge = |image: &Pixmap| {
        image
            .pixels()
            .as_chunks::<64>()
            .0
            .iter()
            .find_map(|row| row.iter().position(|pixel| pixel.alpha() > 128))
            .unwrap()
    };
    assert!(coverage(&bold) > coverage(&normal));
    assert!(left_edge(&italic) > left_edge(&normal));
}

#[test]
fn rtl_text_reorders_the_styled_spans() {
    use svgkit::node::{Text, element::Element};
    use write_fonts::tables::cmap::Cmap;

    let bytes = sfnt(FIXTURE.to_vec()).unwrap();
    let base = FontRef::new(&bytes).unwrap();
    let glyph = base.charmap().map('A').unwrap();
    let mapping = Cmap::from_mappings([('א', glyph), ('ב', glyph)]).unwrap();
    let mapping = write_fonts::dump_table(&mapping).unwrap();
    let bytes = font_with_tables(&[(*b"cmap", mapping)]);
    let options = no_fonts();
    let fixture = crate::render::FontFace {
        family: "Fixture".into(),
        weight: FontWeight::Normal,
        style: None,
        url: String::new(),
        format: None,
        chars: Rc::new(std::collections::HashSet::<char>::new()),
        unicode_range: None,
        metrics_match: true,
    };
    let mut options = options;
    options.family.push("Fixture".into());
    options.faces.push(fixture);
    let fonts = Fonts::new(&options, vec![bytes]).unwrap();
    fonts.system.set(fontdb::Database::new());
    assert!(fonts.split("", Style::default()).is_empty());

    let mut text = Element::new("text");
    text.assign("y", "20");
    for (character, color) in [("א", "red"), ("ב", "blue")] {
        let mut span = Element::new("tspan");
        span.assign("fill", color);
        span.append(Text::new(character));
        text.append(span);
    }
    let mut target = Pixmap::new(64, 32).unwrap();
    fonts.draw(&mut target, &text, Style::default()).unwrap();
    let columns = |is_color: fn(PremultipliedColorU8) -> bool| {
        target
            .pixels()
            .iter()
            .enumerate()
            .filter_map(|(i, p)| is_color(*p).then_some(i % 64))
            .min()
            .unwrap()
    };
    assert!(columns(|p| p.blue() > 0) < columns(|p| p.red() > 0));
}

#[test]
fn italic_and_oblique_axes_avoid_synthetic_slant() {
    use write_fonts::{
        tables::fvar::{AxisInstanceArrays, Fvar, VariationAxisRecord},
        types::{Fixed, NameId},
    };

    let axes_font = |tag: &[u8; 4], min: f64, max: f64| {
        let axis = VariationAxisRecord::new(
            Tag::new(tag),
            Fixed::from_f64(min),
            Fixed::ZERO,
            Fixed::from_f64(max),
            0,
            NameId::new(256),
        );
        let table = Fvar::new(AxisInstanceArrays::new(vec![axis], vec![]));
        font_with_tables(&[(*b"fvar", write_fonts::dump_table(&table).unwrap())])
    };
    let mut style = Style::default();
    style.italic = true;
    let italic = axes_font(b"ital", 0.0, 1.0);
    let italic = FaceAppearance::new(&FontRef::new(&italic).unwrap(), style);
    assert_eq!(italic.slant, 0.0);
    assert_eq!(italic.axes[1], ("ital", 1.0));

    let oblique = axes_font(b"slnt", -12.0, 0.0);
    let oblique = FaceAppearance::new(&FontRef::new(&oblique).unwrap(), style);
    assert_eq!(oblique.slant, 0.0);
    assert_eq!(oblique.axes[2], ("slnt", -12.0));
}

#[test]
fn text_length_spacing_keeps_combining_glyphs_in_the_same_cluster() {
    use write_fonts::tables::cmap::Cmap;

    let bytes = sfnt(FIXTURE.to_vec()).unwrap();
    let base = FontRef::new(&bytes).unwrap();
    let glyph = base.charmap().map('A').unwrap();
    let mark = base.charmap().map('Q').unwrap();
    let mapping = Cmap::from_mappings([('A', glyph), ('\u{0301}', mark)]).unwrap();
    let mapping = write_fonts::dump_table(&mapping).unwrap();
    let face = Rc::new(Face::new(font_with_tables(&[(*b"cmap", mapping)]), 0).unwrap());
    let shape = || {
        face.shape(
            shaping_buffer("A\u{0301}A", 0.."A\u{0301}A".len()),
            Style::default(),
            0.0,
            Direction::LeftToRight,
            None,
        )
        .unwrap()
    };
    let run = shape();
    assert_eq!(run.clusters, 2);
    assert_eq!(
        run.glyphs
            .iter()
            .map(|glyph| glyph.cluster)
            .collect::<Vec<_>>(),
        [0, 0, 1]
    );

    let render = |spacing, first_cluster_only| {
        let mut image = Pixmap::new(96, 40).unwrap();
        let mut run = shape();
        if first_cluster_only {
            run.glyphs.retain(|glyph| glyph.cluster == 0);
        }
        run.draw(&mut image, 4.0, 24.0, spacing, 0).unwrap();
        image
    };
    assert_ne!(render(0.0, false).data(), render(16.0, false).data());
    assert_eq!(render(0.0, true).data(), render(16.0, true).data());
}

#[test]
fn a_title_family_does_not_supply_terminal_fallback_glyphs() {
    use crate::render::FontFace;
    use svgkit::node::{Text, element::Element};
    use write_fonts::tables::cmap::Cmap;

    const PRIVATE_CHARACTER: char = '\u{e000}';
    let bytes = sfnt(FIXTURE.to_vec()).unwrap();
    let base = FontRef::new(&bytes).unwrap();
    let glyph = base.charmap().map('A').unwrap();
    let mapping = Cmap::from_mappings([(PRIVATE_CHARACTER, glyph)]).unwrap();
    let mapping = write_fonts::dump_table(&mapping).unwrap();

    let face = |family: &str| FontFace {
        family: family.into(),
        weight: FontWeight::Normal,
        style: None,
        url: String::new(),
        format: None,
        chars: Rc::new(std::collections::HashSet::<char>::new()),
        unicode_range: None,
        metrics_match: true,
    };
    let mut options = no_fonts();
    options.family.push("Terminal".into());
    let bytes = font_with_tables(&[(*b"cmap", mapping)]);
    let render = |options: &FontOptions, family: &str| {
        let fonts = Fonts::new(options, vec![bytes.clone(); options.faces.len()]).unwrap();
        fonts.system.set(fontdb::Database::new());
        let mut text = Element::new("text");
        text.assign("y", "20");
        text.append(Text::new(PRIVATE_CHARACTER.to_string()));
        let mut pixels = Pixmap::new(40, 32).unwrap();
        let mut style = Style::default();
        let families = [family.into()];
        style.font_families = Some(&families);
        fonts.draw(&mut pixels, &text, style).unwrap();
        pixels
    };
    let without_title_face = render(&options, "Terminal");
    options.faces.push(face("Title"));
    assert_eq!(
        without_title_face.data(),
        render(&options, "Terminal").data()
    );
    assert!(
        render(&options, "Title")
            .pixels()
            .iter()
            .any(|pixel| pixel.alpha() > 0)
    );
}

#[test]
fn arabic_letters_join_across_foreground_colors() {
    use skrifa::raw::tables::glyf::CurvePoint;
    use svgkit::node::{Text, element::Element};
    use write_fonts::from_obj::ToOwnedTable;
    use write_fonts::tables::{
        cmap::Cmap,
        glyf::{GlyfLocaBuilder, SimpleGlyph},
        gsub::{Gsub, SingleSubst, SingleSubstFormat2, SubstitutionLookup},
        layout::{
            CoverageTable, Feature, FeatureList, FeatureRecord, LangSys, Lookup, LookupFlag,
            LookupList, Script, ScriptList, ScriptRecord,
        },
    };

    let bytes = sfnt(FIXTURE.to_vec()).unwrap();
    let base = FontRef::new(&bytes).unwrap();
    let glyph = base.charmap().map('A').unwrap();
    let initial = base.charmap().map('Q').unwrap();
    let final_form = base.charmap().map('Z').unwrap();
    let cmap = Cmap::from_mappings([('ب', glyph)]).unwrap();
    let gsub = Gsub::new(
        ScriptList::new(vec![ScriptRecord::new(
            Tag::new(b"arab"),
            Script::new(Some(LangSys::new(vec![0, 1])), vec![]),
        )]),
        FeatureList::new(vec![
            FeatureRecord::new(Tag::new(b"fina"), Feature::new(None, vec![0])),
            FeatureRecord::new(Tag::new(b"init"), Feature::new(None, vec![1])),
        ]),
        LookupList::new(
            [final_form, initial]
                .map(|joined| {
                    SubstitutionLookup::Single(Lookup::new(
                        LookupFlag::empty(),
                        vec![SingleSubst::Format2(SingleSubstFormat2::new(
                            CoverageTable::format_1(vec![glyph.try_into().unwrap()]),
                            vec![joined.try_into().unwrap()],
                        ))],
                    ))
                })
                .into(),
        ),
    );
    // Give the three forms distinct heights so swapped context is visible.
    let mut outlines = GlyfLocaBuilder::new();
    for id in 0..u32::from(base.maxp().unwrap().num_glyphs()) {
        let height = match GlyphId::new(id) {
            id if id == initial => 400,
            id if id == final_form => 700,
            _ => 200,
        };
        let mut outline = SimpleGlyph {
            contours: vec![
                vec![
                    CurvePoint::on_curve(100, 0),
                    CurvePoint::on_curve(300, height),
                    CurvePoint::on_curve(500, 0),
                ]
                .into(),
            ],
            ..Default::default()
        };
        outline.recompute_bounding_box();
        outlines.add_glyph(&outline).unwrap();
    }
    let (glyf, loca, format) = outlines.build();
    let mut head: write_fonts::tables::head::Head = base.head().unwrap().to_owned_table();
    head.index_to_loc_format = format as i16;
    let make_face = |cmap: &Cmap| {
        font_with_tables(&[
            (*b"cmap", write_fonts::dump_table(cmap).unwrap()),
            (*b"GSUB", write_fonts::dump_table(&gsub).unwrap()),
            (*b"glyf", write_fonts::dump_table(&glyf).unwrap()),
            (*b"loca", write_fonts::dump_table(&loca).unwrap()),
            (*b"head", write_fonts::dump_table(&head).unwrap()),
        ])
    };

    let mut options = no_fonts();
    options.family.push("Fixture".into());
    options.faces.push(crate::render::FontFace {
        family: "Fixture".into(),
        weight: FontWeight::Normal,
        style: None,
        url: String::new(),
        format: None,
        chars: Rc::new(std::collections::HashSet::<char>::new()),
        unicode_range: None,
        metrics_match: true,
    });
    options.family.push("Marked".into());
    options.faces.push(crate::render::FontFace {
        family: "Marked".into(),
        weight: FontWeight::Normal,
        style: None,
        url: String::new(),
        format: None,
        chars: Rc::new(HashSet::from(['ب', '\u{64e}'])),
        unicode_range: None,
        metrics_match: false,
    });
    let marked = Cmap::from_mappings([('ب', glyph), ('\u{64e}', glyph)]).unwrap();
    let fonts = Fonts::new(&options, vec![make_face(&cmap), make_face(&marked)]).unwrap();

    fonts.system.set(fontdb::Database::new());

    let render = |spans: &[(&str, &str)], width: Option<u32>| {
        let mut text = Element::new("text");
        text.assign("y", 18);
        for &(content, fill) in spans {
            let mut span = Element::new("tspan");
            span.assign("fill", fill);
            if let Some(width) = width
                && fill == "red"
            {
                span.assign("textLength", width);
            }
            span.append(Text::new(content));
            text.append(span);
        }
        let mut target = Pixmap::new(64, 24).unwrap();
        fonts.draw(&mut target, &text, Style::default()).unwrap();
        target
    };
    let alpha = |image: &Pixmap| {
        image
            .pixels()
            .iter()
            .map(|pixel| pixel.alpha())
            .collect::<Vec<_>>()
    };

    let same_color = render(&[("بب", "black")], None);
    let split = render(&[("ب", "red"), ("ب", "blue")], None);
    assert!(split.pixels().iter().any(|pixel| pixel.red() > 0));
    assert!(split.pixels().iter().any(|pixel| pixel.blue() > 0));
    assert_ne!(alpha(&same_color), alpha(&render(&[("ب", "black")], None)));
    assert_eq!(alpha(&split), alpha(&same_color));

    // RTL puts the blue initial form after the constrained fallback in visual order.
    let marked = "ب\u{64e}";
    assert!(Rc::ptr_eq(
        &fonts.select(marked, Style::default()).unwrap(),
        &fonts.faces[1]
    ));
    let blue_bounds = |width| {
        let mut image = render(
            &[("ب", "blue"), (marked, "red"), ("ب", "black")],
            Some(width),
        );
        for pixel in image.pixels_mut() {
            if pixel.blue() == 0 {
                *pixel = PremultipliedColorU8::TRANSPARENT;
            }
        }
        pixel_bounds(&image)
    };
    let short = blue_bounds(16);
    let long = blue_bounds(28);
    assert_eq!(short.0 + 12, long.0);
    assert_eq!(short.1, long.1);
    assert!(short.1 < pixel_bounds(&render(&[("ب", "blue")], None)).1);
}

fn pixel_bounds(image: &Pixmap) -> (u32, u32, u32, u32) {
    let mut pixels = (0..image.height()).flat_map(|y| {
        (0..image.width())
            .filter(move |&x| image.pixel(x, y).unwrap().alpha() != 0)
            .map(move |x| (x, y))
    });
    let (x, y) = pixels.next().expect("painted glyph");
    pixels.fold((x, y, x, y), |(left, top, right, bottom), (x, y)| {
        (left.min(x), top.min(y), right.max(x), bottom.max(y))
    })
}

#[test]
fn right_to_left_text_keeps_terminal_paragraph_direction() {
    for text in ["שלום hello", "        שלום"] {
        let items = item::visual_items(text);
        assert_eq!(items[0].bytes.start, 0);
        assert_eq!(items.last().unwrap().bytes.end, text.len());
    }
}

#[test]
fn colr_v1_only_glyph_uses_the_next_configured_family() {
    use write_fonts::tables::colr::{BaseGlyphList, BaseGlyphPaint, Colr, PaintSolid};

    let base = sfnt(FIXTURE.to_vec()).unwrap();
    let font = FontRef::new(&base).unwrap();
    let glyph = font.charmap().map('A').unwrap();
    let colr = Colr {
        base_glyph_list: Some(BaseGlyphList::new(
            1,
            vec![BaseGlyphPaint::new(
                (glyph.to_u32() as u16).into(),
                PaintSolid::new(0, Default::default()).into(),
            )],
        ))
        .into(),
        ..Colr::default()
    };
    let colr = write_fonts::dump_table(&colr).unwrap();
    let mut options = no_fonts();
    options.family = vec!["Color".into(), "Outline".into()];
    options.faces = options
        .family
        .iter()
        .map(|family| crate::render::FontFace {
            family: family.clone(),
            weight: FontWeight::Normal,
            style: None,
            url: String::new(),
            format: None,
            chars: Rc::new(HashSet::from(['A'])),
            unicode_range: None,
            metrics_match: true,
        })
        .collect();
    let fonts = Fonts::new(
        &options,
        vec![font_with_tables(&[(*b"COLR", colr)]), FIXTURE.to_vec()],
    )
    .unwrap();
    fonts.system.set(fontdb::Database::new());
    let selected = fonts.select("A", Style::default()).unwrap();
    assert!(Rc::ptr_eq(&selected, &fonts.faces[1]));
    assert!(fonts.unresolved.borrow().is_empty());
}

#[test]
fn monochrome_strike_is_used_only_when_no_outline_can_be_drawn() {
    let base = sfnt(FIXTURE.to_vec()).unwrap();
    let font = FontRef::new(&base).unwrap();
    let glyph = font.charmap().map('A').unwrap().to_u32() as u16;
    let glyph = glyph.to_be_bytes();

    // One size record, one index subtable, and a one-pixel mask for A.
    let mut locations = vec![0, 2, 0, 0, 0, 0, 0, 1];
    locations.extend([0, 0, 0, 56, 0, 0, 0, 24, 0, 0, 0, 1, 0, 0, 0, 0]);
    locations.extend([0; 24]); // Horizontal and vertical line metrics.
    locations.extend(glyph);
    locations.extend(glyph);
    locations.extend([8, 8, 1, 1]);
    locations.extend(glyph);
    locations.extend(glyph);
    locations.extend([0, 0, 0, 8]);
    locations.extend([0, 1, 0, 1, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 6]);
    let data = vec![0, 2, 0, 0, 1, 1, 0, 1, 8, 0x80];
    let tables = [(*b"EBLC", locations), (*b"EBDT", data)];
    let with_bitmap = font_with_tables(&tables);
    let without_outline =
        font_with_tables(&[tables[0].clone(), tables[1].clone(), (*b"loca", vec![])]);
    let render = |bytes| {
        let face = Rc::new(Face::new(bytes, 0).unwrap());
        let run = face
            .shape(
                shaping_buffer("A", 0..1),
                Style::default(),
                0.0,
                Direction::LeftToRight,
                None,
            )
            .unwrap();
        let mut image = Pixmap::new(32, 32).unwrap();
        run.draw(&mut image, 4.0, 24.0, 0.0, 0).unwrap();
        image
    };
    let outline = render(base);
    assert_eq!(render(with_bitmap).data(), outline.data());
    let bitmap = render(without_outline);
    let (left, top, right, bottom) = pixel_bounds(&bitmap);
    assert!(right - left <= 2 && bottom - top <= 2);
    assert_ne!(bitmap.data(), outline.data());
}

#[test]
fn bitmap_reduction_preserves_fine_color_details_and_placement() {
    let mut strike = Pixmap::new(160, 80).unwrap();
    let color = ColorU8::from_rgba(255, 0, 0, 255).premultiply();
    for (index, pixel) in strike.pixels_mut().iter_mut().enumerate() {
        if index % 160 % 8 < 2 && index / 160 % 8 < 2 {
            *pixel = color;
        }
    }

    let mut target = Pixmap::new(32, 16).unwrap();
    let transform = Transform::from_translate(4.0, 3.0).pre_scale(0.125, 0.125);
    draw_bitmap(&mut target, strike, 0.5, transform).unwrap();

    assert_eq!(pixel_bounds(&target), (4, 3, 23, 12));
    for y in 3..13 {
        for x in 4..24 {
            let pixel = target.pixel(x, y).unwrap();
            assert_eq!(pixel.alpha(), 8);
            assert_eq!(pixel.red(), pixel.alpha());
        }
    }
}

#[test]
fn generic_family_fallback_finds_installed_color_glyphs_after_configured_faces() {
    use write_fonts::tables::{
        cmap::Cmap,
        gsub::{
            Gsub, Ligature, LigatureSet, LigatureSubst, LigatureSubstFormat1, SubstitutionLookup,
        },
        layout::{
            CoverageTable, Feature, FeatureList, FeatureRecord, LangSys, Lookup, LookupFlag,
            LookupList, Script, ScriptList, ScriptRecord,
        },
    };

    let base = sfnt(FIXTURE.to_vec()).unwrap();
    let font = FontRef::new(&base).unwrap();
    let first = font.charmap().map('A').unwrap();
    let second = font.charmap().map('Q').unwrap();
    let joined = font.charmap().map('Z').unwrap();
    let flag = "🇯🇵";
    let cmap =
        Cmap::from_mappings([('A', first), ('🏹', joined), ('🇯', first), ('🇵', second)]).unwrap();
    let gsub = Gsub::new(
        ScriptList::new(vec![ScriptRecord::new(
            Tag::new(b"DFLT"),
            Script::new(Some(LangSys::new(vec![0])), vec![]),
        )]),
        FeatureList::new(vec![FeatureRecord::new(
            Tag::new(b"liga"),
            Feature::new(None, vec![0]),
        )]),
        LookupList::new(vec![SubstitutionLookup::Ligature(Lookup::new(
            LookupFlag::empty(),
            vec![LigatureSubst::Format1(LigatureSubstFormat1::new(
                CoverageTable::format_1(vec![first.try_into().unwrap()]),
                vec![LigatureSet::new(vec![Ligature::new(
                    joined.try_into().unwrap(),
                    vec![second.try_into().unwrap()],
                )])],
            ))],
        ))]),
    );
    let mut colr = vec![0, 0, 0, 1, 0, 0, 0, 14, 0, 0, 0, 20, 0, 1];
    let glyph = (joined.to_u32() as u16).to_be_bytes();
    colr.extend(glyph);
    colr.extend([0, 0, 0, 1]);
    colr.extend(glyph);
    colr.extend([0, 0]);
    let cpal = vec![0, 0, 0, 1, 0, 1, 0, 1, 0, 0, 0, 14, 0, 0, 0, 0, 255, 255];
    let color_font = font_with_tables(&[
        (*b"cmap", write_fonts::dump_table(&cmap).unwrap()),
        (*b"GSUB", write_fonts::dump_table(&gsub).unwrap()),
        (*b"COLR", colr),
        (*b"CPAL", cpal),
    ]);

    let name = "Configured Mono".to_string();
    let mut options = no_fonts();
    options.family = vec![name.clone(), "MoNoSpace".into()];
    options.faces.push(crate::render::FontFace {
        family: name.clone(),
        weight: FontWeight::Normal,
        style: None,
        url: String::new(),
        format: None,
        chars: Rc::new(HashSet::from(['A'])),
        unicode_range: None,
        metrics_match: true,
    });
    let fonts = Fonts::new(&options, vec![FIXTURE.to_vec()]).unwrap();
    let mut database = fontdb::Database::new();
    database.push_face_info(fontdb::FaceInfo {
        id: fontdb::ID::dummy(),
        source: fontdb::Source::Binary(Arc::new(color_font)),
        index: 0,
        families: vec![(
            "Color Fixture".into(),
            fontdb::Language::English_UnitedStates,
        )],
        post_script_name: "ColorFixture".into(),
        style: fontdb::Style::Normal,
        weight: fontdb::Weight::NORMAL,
        stretch: fontdb::Stretch::Normal,
        monospaced: false,
    });
    fonts.system.set(database);

    let style = Style::default();
    let regular = fonts.select("A", style).unwrap();
    assert!(Rc::ptr_eq(&regular, &fonts.faces[0]));
    assert!(Rc::ptr_eq(
        &fonts.select("界", style).unwrap(),
        &fonts.faces[0]
    ));
    assert!(fonts.system_faces.borrow().is_empty());
    let runs = fonts.split(flag, style);
    let [(Some(color), range)] = runs.as_slice() else {
        panic!("the flag must use one fallback run");
    };
    assert_eq!(*range, 0..flag.len());
    assert!(!Rc::ptr_eq(color, &fonts.faces[0]));
    let run = color
        .shape(
            shaping_buffer(flag, range.clone()),
            style,
            0.0,
            Direction::LeftToRight,
            None,
        )
        .unwrap();
    assert_eq!(run.glyphs.len(), 1);
    assert_eq!(run.glyphs[0].id, joined);
    assert!(Rc::ptr_eq(&fonts.select("🏹", style).unwrap(), color));
    assert_eq!(*fonts.unresolved.borrow(), HashSet::from(['界']));

    let strict = [name];
    let mut style = style;
    style.font_families = Some(&strict);
    assert!(Rc::ptr_eq(
        &fonts.select("🏹", style).unwrap(),
        &fonts.faces[0]
    ));
    assert!(fonts.unresolved.borrow().contains(&'🏹'));
}

#[test]
fn generic_fallback_can_use_an_unlisted_outline_face_for_cjk() {
    use write_fonts::tables::cmap::Cmap;
    let base = sfnt(FIXTURE.to_vec()).unwrap();
    let glyph = FontRef::new(&base).unwrap().charmap().map('A').unwrap();
    let cmap = Cmap::from_mappings([('漢', glyph)]).unwrap();
    let outline = font_with_tables(&[(*b"cmap", write_fonts::dump_table(&cmap).unwrap())]);
    let mut options = no_fonts();
    options.family.push("monospace".into());
    let fonts = Fonts::new(&options, Vec::new()).unwrap();
    let mut database = fontdb::Database::new();
    use write_fonts::from_obj::ToOwnedTable;
    let mut head: write_fonts::tables::head::Head = FontRef::new(&base)
        .unwrap()
        .head()
        .unwrap()
        .to_owned_table();
    head.flags |= skrifa::raw::tables::head::Flags::LAST_RESORT_FONT;
    let placeholder = font_with_tables(&[
        (*b"head", write_fonts::dump_table(&head).unwrap()),
        (*b"cmap", write_fonts::dump_table(&cmap).unwrap()),
    ]);
    for (name, bytes) in [("Placeholder", placeholder), ("Outline", outline)] {
        database.push_face_info(fontdb::FaceInfo {
            id: fontdb::ID::dummy(),
            source: fontdb::Source::Binary(Arc::new(bytes)),
            index: 0,
            families: vec![(name.into(), fontdb::Language::English_UnitedStates)],
            post_script_name: name.into(),
            style: fontdb::Style::Normal,
            weight: fontdb::Weight::NORMAL,
            stretch: fontdb::Stretch::Normal,
            monospaced: false,
        });
    }
    fonts.system.set(database);
    let style = Style::default();
    let face = fonts.select("漢", style).unwrap();
    assert_eq!(face.font_ref().charmap().map('漢'), Some(glyph));
    assert!(
        !face
            .font_ref()
            .head()
            .unwrap()
            .flags()
            .contains(skrifa::raw::tables::head::Flags::LAST_RESORT_FONT)
    );
    let strict = ["Unrelated".into()];
    let mut style = style;
    style.font_families = Some(&strict);
    assert!(fonts.select("漢", style).is_none());
}
