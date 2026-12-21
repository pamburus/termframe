//! Lowers the geometry of the shared artwork to tiny-skia paths.

use anyhow::{Context, bail};
use svgkit::Node;
use svgtypes::{SimplePathSegment, SimplifyingPathParser, TransformListParser, TransformListToken};
use tiny_skia::{Path, PathBuilder, Rect, Transform};

pub(super) fn attribute<'a>(node: &'a dyn Node, name: &str) -> Option<&'a str> {
    node.get_attributes()?.get(name).map(|value| value.as_ref())
}

pub(super) fn number(node: &dyn Node, name: &str, default: f32) -> f32 {
    attribute(node, name)
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

pub(super) fn length(node: &dyn Node, name: &str, em: f32, axis: f32, default: f32) -> f32 {
    let Some(value) = attribute(node, name) else {
        return default;
    };
    if let Some(value) = value.strip_suffix("em") {
        value.parse::<f32>().map_or(default, |value| value * em)
    } else if let Some(value) = value.strip_suffix('%') {
        value
            .parse::<f32>()
            .map_or(default, |value| value * axis / 100.0)
    } else {
        value.parse().unwrap_or(default)
    }
}

pub(super) fn transform(node: &dyn Node) -> anyhow::Result<Transform> {
    let mut result = Transform::identity();
    for token in TransformListParser::from(attribute(node, "transform").unwrap_or_default()) {
        let local = match token? {
            TransformListToken::Matrix { a, b, c, d, e, f } => {
                Transform::from_row(a as f32, b as f32, c as f32, d as f32, e as f32, f as f32)
            }
            TransformListToken::Translate { tx, ty } => {
                Transform::from_translate(tx as f32, ty as f32)
            }
            TransformListToken::Scale { sx, sy } => Transform::from_scale(sx as f32, sy as f32),
            TransformListToken::Rotate { angle } => Transform::from_rotate(angle as f32),
            TransformListToken::SkewX { angle } => {
                Transform::from_skew(angle.to_radians().tan() as f32, 0.0)
            }
            TransformListToken::SkewY { angle } => {
                Transform::from_skew(0.0, angle.to_radians().tan() as f32)
            }
        };
        result = result.pre_concat(local);
    }
    Ok(result)
}

pub(super) fn shape(
    node: &dyn Node,
    em: f32,
    (width, height): (f32, f32),
) -> anyhow::Result<Option<Path>> {
    let n = |name| number(node, name, 0.0);
    let shape = match node.get_name() {
        "rect" => {
            let x = length(node, "x", em, width, 0.0);
            let y = length(node, "y", em, height, 0.0);
            let width = length(node, "width", em, width, 0.0);
            let height = length(node, "height", em, height, 0.0);
            Rect::from_xywh(x, y, width, height)
                .map(|rect| rounded_rect(rect, n("rx"), number(node, "ry", n("rx"))))
        }
        "circle" | "ellipse" => {
            let rx = number(node, "rx", n("r"));
            let ry = number(node, "ry", n("r"));
            Rect::from_xywh(n("cx") - rx, n("cy") - ry, rx * 2.0, ry * 2.0)
                .and_then(PathBuilder::from_oval)
        }
        "line" => {
            let mut builder = PathBuilder::new();
            builder.move_to(n("x1"), n("y1"));
            builder.line_to(n("x2"), n("y2"));
            builder.finish()
        }
        "path" => {
            let mut builder = PathBuilder::new();
            for segment in SimplifyingPathParser::from(attribute(node, "d").unwrap_or_default()) {
                match segment.context("invalid path in still artwork")? {
                    SimplePathSegment::MoveTo { x, y } => builder.move_to(x as f32, y as f32),
                    SimplePathSegment::LineTo { x, y } => builder.line_to(x as f32, y as f32),
                    SimplePathSegment::Quadratic { x1, y1, x, y } => {
                        builder.quad_to(x1 as f32, y1 as f32, x as f32, y as f32)
                    }
                    SimplePathSegment::CurveTo {
                        x1,
                        y1,
                        x2,
                        y2,
                        x,
                        y,
                    } => builder.cubic_to(
                        x1 as f32, y1 as f32, x2 as f32, y2 as f32, x as f32, y as f32,
                    ),
                    SimplePathSegment::ClosePath => builder.close(),
                }
            }
            builder.finish()
        }
        name => bail!("unsupported native artwork geometry {name}"),
    };
    Ok(shape)
}

fn rounded_rect(rect: Rect, rx: f32, ry: f32) -> Path {
    let rx = rx.clamp(0.0, rect.width() / 2.0);
    let ry = ry.clamp(0.0, rect.height() / 2.0);
    if rx == 0.0 || ry == 0.0 {
        return PathBuilder::from_rect(rect);
    }
    let [l, t, r, b] = [rect.left(), rect.top(), rect.right(), rect.bottom()];
    let [kx, ky] = [0.552_284_8 * rx, 0.552_284_8 * ry];
    let mut path = PathBuilder::new();
    path.move_to(l + rx, t);
    path.line_to(r - rx, t);
    path.cubic_to(r - rx + kx, t, r, t + ry - ky, r, t + ry);
    path.line_to(r, b - ry);
    path.cubic_to(r, b - ry + ky, r - rx + kx, b, r - rx, b);
    path.line_to(l + rx, b);
    path.cubic_to(l + rx - kx, b, l, b - ry + ky, l, b - ry);
    path.line_to(l, t + ry);
    path.cubic_to(l, t + ry - ky, l + rx - kx, t, l + rx, t);
    path.close();
    path.finish()
        .expect("rounded rectangle has a nonempty path")
}

#[cfg(test)]
mod tests;
