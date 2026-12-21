use std::io::Cursor;

use super::*;

#[test]
fn native_png_uses_artwork_dimensions_scale_and_density() {
    let options = Options::new(2.0, 72.0).unwrap();
    assert_eq!(options.dimensions((2.2, 3.1)).unwrap(), (5, 7));
    assert_eq!(options.pixels_per_meter, 5669);
    assert!(options.dimensions((0.0, 3.1)).is_err());
    assert!(options.dimensions((10_000.0, 10_000.0)).is_err());
}

#[test]
fn writes_rgba_pixels_and_explicit_density() {
    let options = Options::new(2.0, 96.0).unwrap();
    let mut pixmap = Pixmap::new(6, 8).unwrap();
    pixmap.fill(tiny_skia::Color::from_rgba8(255, 0, 0, 128));
    let output = options.encode(pixmap).unwrap();
    let mut reader = png::Decoder::new(Cursor::new(output)).read_info().unwrap();
    let dimensions = reader.info().pixel_dims.unwrap();
    assert_eq!(dimensions.xppu, 7559);
    assert_eq!(dimensions.yppu, 7559);
    assert_eq!(dimensions.unit, png::Unit::Meter);
    let mut result = [0; 6 * 8 * 4];
    reader.next_frame(&mut result).unwrap();
    assert!(
        result
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| *pixel == [255, 0, 0, 128])
    );
}

#[test]
fn invalid_png_options_are_rejected() {
    for (scale, dpi) in [(0.0, 72.0), (f32::INFINITY, 72.0), (2.0, 1e9), (2.0, 0.0)] {
        assert!(Options::new(scale, dpi).is_err());
    }
}
