use super::{
    ordered::{ByIndex, Labels, Ordered},
    types::Percentage,
};

/// Offset and opacity percentages in nondecreasing offset order.
pub type GradientStops = Ordered<[Percentage; 2], ByIndex<0, Gradient>>;

#[derive(Debug, Clone)]
pub struct Gradient;

impl Labels for Gradient {
    const LIST: &'static str = "a list of gradient stops";
    const ITEM: &'static str = "an offset and opacity pair";
    const KEY: &'static str = "offset";
}
