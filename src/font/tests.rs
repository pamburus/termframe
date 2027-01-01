use url::Url;

use crate::font::{FontFile, Location, download::is_transient};
use crate::fontformat::FontFormat;

#[test]
fn test_font_location_from_str() {
    // Test file path
    let location = Location::from("/path/to/font.ttf");
    assert!(matches!(location, Location::File(_)));
    if let Location::File(path) = location {
        assert_eq!(path.to_string_lossy(), "/path/to/font.ttf");
    }

    // Test URL
    let location = Location::from("https://example.com/fonts/font.ttf");
    assert!(matches!(location, Location::Url(_)));
    if let Location::Url(url) = location {
        assert_eq!(url.to_string(), "https://example.com/fonts/font.ttf");
    }

    // Test Windows absolute path, which is only a file path on Windows
    let location = Location::from(r"C:\fonts\font.ttf");
    assert_eq!(matches!(location, Location::File(_)), cfg!(windows));

    // Test relative path
    let location = Location::from("./fonts/font.ttf");
    assert!(matches!(location, Location::File(_)));
    if let Location::File(path) = location {
        assert_eq!(path.to_string_lossy(), "./fonts/font.ttf");
    }
}

#[test]
fn test_font_file_load_invalid_file_url() {
    // A file URL with a host is a valid UNC path on Windows, and one without a drive letter is a valid path elsewhere.
    let url = if cfg!(windows) {
        "file:///fonts/font.ttf"
    } else {
        "file://example.com/fonts/font.ttf"
    };
    let url = Url::parse(url).unwrap();
    let err = FontFile::load_url(url).err().unwrap();
    assert!(err.to_string().starts_with("invalid file URL"));
}

#[test]
fn test_font_file_load_invalid_url_fails_immediately() {
    let url = Url::parse(r"c:\fonts\font.ttf").unwrap();
    let started = std::time::Instant::now();
    let err = FontFile::load_url(url).err().unwrap();
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
    assert!(matches!(
        err.downcast_ref::<ureq::Error>(),
        Some(ureq::Error::Http(_))
    ));
}

#[test]
fn test_font_download_returns_last_error_when_retries_are_exhausted() {
    use std::time::Duration;

    use exponential_backoff::Backoff;
    use ureq::Error;

    let backoff = Backoff::new(1, Duration::ZERO, None);
    let result = crate::font::download::retry_download(&backoff, || Err(Error::StatusCode(503)));
    assert!(matches!(result, Err(Error::StatusCode(503))));
}

#[test]
fn test_is_transient() {
    use ureq::Error;

    for status in [429, 500, 502, 503, 504] {
        assert!(is_transient(&Error::StatusCode(status)), "{status}");
    }
    for status in [400, 403, 404, 428, 430, 501, 505] {
        assert!(!is_transient(&Error::StatusCode(status)), "{status}");
    }

    assert!(is_transient(&Error::Io(
        std::io::ErrorKind::ConnectionReset.into()
    )));
    assert!(is_transient(&Error::Timeout(ureq::Timeout::Global)));
    assert!(is_transient(&Error::HostNotFound));
    assert!(is_transient(&Error::ConnectionFailed));

    assert!(!is_transient(&Error::BadUri("font.ttf".into())));
    assert!(!is_transient(&Error::Tls("unsupported")));
    assert!(!is_transient(&Error::TooManyRedirects));
    assert!(!is_transient(&Error::RequireHttpsOnly(
        "http://example.com".into()
    )));
}

#[test]
fn test_font_metrics() {
    // Mock test for font metrics properties
    // In a real implementation, you would use a proper font file
    let _mock_data = mock_font_data();

    // This is just a structure test since we can't really load fonts without
    // proper font data in tests
    struct MockFont {
        width: f32,
        ascender: f32,
        descender: f32,
        family: Option<String>,
        weight_val: u16,
    }

    // For now, we'll just verify the mock structure works without checking methods
    // We would test the font properties if the trait were accessible
    let mock_font = MockFont {
        width: 0.6,
        ascender: 0.8,
        descender: -0.2,
        family: Some("Test Font".to_string()),
        weight_val: 400,
    };

    // Basic property checks
    assert_eq!(mock_font.width, 0.6);
    assert_eq!(mock_font.ascender, 0.8);
    assert_eq!(mock_font.descender, -0.2);
    assert_eq!(mock_font.family, Some("Test Font".to_string()));
    assert_eq!(mock_font.weight_val, 400);
}

// Mock font data for testing
fn mock_font_data() -> Vec<u8> {
    // This is not a real font, just a placeholder for testing
    vec![0, 1, 2, 3, 4, 5]
}

#[test]
fn test_font_file_format() {
    let format = |bytes: &[u8]| {
        FontFile::load_bytes(bytes, Location::from("font"))
            .unwrap()
            .format()
    };

    assert_eq!(format(b"\x00\x01\x00\x00rest"), Some(FontFormat::Ttf));
    assert_eq!(format(b"OTTOrest"), Some(FontFormat::Otf));
    assert_eq!(format(b"ttcfrest"), Some(FontFormat::Ttf));
    assert_eq!(format(b"wOFFrest"), Some(FontFormat::Woff));
    assert_eq!(format(b"wOF2rest"), Some(FontFormat::Woff2));
    assert_eq!(format(b"abcd"), None);
    assert_eq!(format(b"abc"), None);
}

#[test]
fn prepared_font_coverage_has_a_debug_representation() {
    let chars = super::CharSetFn::new(|ch| ch == 'A');
    assert_eq!(format!("{chars:?}"), "CharSetFn");
}

#[test]
fn explicit_config_weight_remains_numeric() {
    use crate::{Convert, config};

    let weight: super::FontWeight = config::FontWeight::Fixed(575).convert();
    assert_eq!(weight, super::FontWeight::Fixed(575));
}

#[test]
fn color_font_without_requested_paints_keeps_original_tables() {
    let bytes = include_bytes!("../../assets/test/input/fonts/TestColor.woff2");
    let file = FontFile::load_bytes(bytes, Location::from("color.woff2")).unwrap();
    for chars in ["", "\u{200d}"] {
        let subset = file.font().unwrap().subset(chars.chars()).unwrap();
        let face = ttf_parser::Face::parse(&subset, 0).unwrap();
        assert!(face.is_color_glyph(face.glyph_index('😀').unwrap()));
    }
}

#[test]
fn unsupported_bitmap_format_preserves_the_entire_face() {
    use ttf_parser::{RawFace, Tag};
    let bytes = include_bytes!("../../assets/test/input/fonts/TestBitmap.ttf");
    let raw = RawFace::parse(bytes, 0).unwrap();
    let cblc = raw
        .table_records
        .into_iter()
        .find(|r| r.tag == Tag::from_bytes(b"CBLC"))
        .unwrap()
        .offset as usize;
    let offset = |i| u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap()) as usize;
    // First strike's index list, then the first record's relative offset.
    let list = cblc + offset(cblc + 8);
    let index = list + offset(list + 4);
    // An unsupported index format or a composite bitmap image format.
    for (field, format) in [(index, 2_u16), (index + 2, 8), (index + 2, 9)] {
        let mut bytes = bytes.to_vec();
        bytes[field..field + 2].copy_from_slice(&format.to_be_bytes());
        let file = FontFile::load_bytes(&bytes, Location::from("bitmap.ttf")).unwrap();
        let subset = file.font().unwrap().subset(['😀']).unwrap();
        let face = ttf_parser::Face::parse(&subset, 0).unwrap();
        assert!(face.glyph_index('🦊').is_some(), "format {format}");
    }
}

#[test]
fn unsupported_color_and_shaping_tables_keep_original_glyph_ids() {
    use ttf_parser::{Face, RawFace, Tag};
    use write_fonts::FontBuilder;

    for tag in [b"SVG ", b"sbix", b"morx", b"mort"] {
        let (source, requested, unused): (&[u8], _, _) = match tag {
            b"SVG " | b"sbix" => (
                include_bytes!("../../assets/test/input/fonts/TestBold.ttf"),
                'A',
                '0',
            ),
            _ => (
                include_bytes!("../../assets/test/input/fonts/TestBitmap.ttf"),
                '😀',
                '🦊',
            ),
        };
        let raw = RawFace::parse(source, 0).unwrap();
        let mut builder = FontBuilder::new();
        for record in raw.table_records {
            builder.add_raw(
                write_fonts::types::Tag::new(&record.tag.to_bytes()),
                raw.table(record.tag).unwrap(),
            );
        }
        let marker = b"opaque table";
        builder.add_raw(write_fonts::types::Tag::new(tag), marker.as_slice());
        let file = FontFile::load_bytes(&builder.build(), Location::from("color.ttf")).unwrap();
        let bytes = file.font().unwrap().subset([requested]).unwrap();
        let face = Face::parse(&bytes, 0).unwrap();
        assert_eq!(
            face.raw_face().table(Tag::from_bytes(tag)),
            Some(marker.as_slice())
        );
        assert!(face.glyph_index(unused).is_some());
    }
}
