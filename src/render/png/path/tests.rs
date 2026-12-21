use super::*;
use svgkit::node::element::Element;

#[test]
fn transforms_compose_in_artwork_order() {
    let mut node = Element::new("g");
    node.assign(
        "transform",
        "matrix(1 0 0 1 2 3) rotate(90) skewX(45) skewY(45) translate(1 2) scale(2)",
    );
    let mut points = [tiny_skia::Point::from_xy(1.0, 1.0)];
    transform(&node).unwrap().map_points(&mut points);
    assert!((points[0].x + 5.0).abs() < 0.001);
    assert!((points[0].y - 13.0).abs() < 0.001);
    node.assign("transform", "rotate(bad)");
    assert!(transform(&node).is_err());
}

#[test]
fn geometry_handles_percentage_lengths_curves_and_empty_shapes() {
    let mut rect = Element::new("rect");
    rect.assign("width", "25%");
    rect.assign("height", "2em");
    let path = shape(&rect, 8.0, (80.0, 60.0)).unwrap().unwrap();
    assert_eq!(
        (path.bounds().width(), path.bounds().height()),
        (20.0, 16.0)
    );
    rect.assign("width", "NaN");
    assert!(shape(&rect, 8.0, (80.0, 60.0)).unwrap().is_none());

    let mut node = Element::new("path");
    node.assign("d", "M0 0 Q2 3 4 0 C5 7 8 9 10 0 Z");
    let path = shape(&node, 8.0, (80.0, 60.0)).unwrap().unwrap();
    assert_eq!(path.bounds().width(), 10.0);
    assert!(path.bounds().height() >= 7.0);
    node.assign("d", "M0 0 Qinvalid");
    assert!(shape(&node, 8.0, (80.0, 60.0)).is_err());
    assert!(shape(&Element::new("polygon"), 8.0, (80.0, 60.0)).is_err());
}
