//! Where relation lines run between table cards.

use super::{Point, CARD_BORDER, CARD_WIDTH, HEADER_HEIGHT, ROW_HEIGHT};

const MIN_CURVE: f64 = 48.0;
/// Cards closer than this horizontally count as overlapping, so a line
/// between them loops out the right side instead of crossing a card.
const SIDE_GAP: f64 = 24.0;

#[allow(clippy::cast_precision_loss)]
pub fn column_anchor_y(card: Point, column_index: usize) -> f64 {
    (column_index as f64 + 0.5).mul_add(ROW_HEIGHT, card.y + CARD_BORDER + HEADER_HEIGHT)
}

/// Which side of a card a relation line leaves from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    /// `1.0` for right, `-1.0` for left: the direction along x the line
    /// heads out in, which is also where its end markers point.
    pub const fn sign(self) -> f64 {
        match self {
            Self::Left => -1.0,
            Self::Right => 1.0,
        }
    }
}

/// One relation line, and the side each end leaves its card on.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeGeometry {
    pub path: String,
    pub from: Point,
    pub from_side: Side,
    pub to: Point,
    pub to_side: Side,
}

/// A bezier from a referencing column's row to the referenced column's row.
/// Cards side by side connect facing sides; overlapping columns of cards
/// (including a self-reference) both exit right and loop around.
pub fn edge_geometry(
    from_card: Point,
    from_row: usize,
    to_card: Point,
    to_row: usize,
) -> EdgeGeometry {
    let (from_side, to_side) = if to_card.x >= from_card.x + CARD_WIDTH + SIDE_GAP {
        (Side::Right, Side::Left)
    } else if from_card.x >= to_card.x + CARD_WIDTH + SIDE_GAP {
        (Side::Left, Side::Right)
    } else {
        (Side::Right, Side::Right)
    };
    let side_x = |card: Point, side: Side| match side {
        Side::Right => card.x + CARD_WIDTH,
        Side::Left => card.x,
    };
    let from = Point {
        x: side_x(from_card, from_side),
        y: column_anchor_y(from_card, from_row),
    };
    let to = Point {
        x: side_x(to_card, to_side),
        y: column_anchor_y(to_card, to_row),
    };
    let (from_dir, to_dir) = (from_side.sign(), to_side.sign());
    let reach = ((to.x - from.x).abs() / 2.0).max(MIN_CURVE);
    let path = format!(
        "M{:.1} {:.1} C{:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
        from.x,
        from.y,
        from_dir.mul_add(reach, from.x),
        from.y,
        to_dir.mul_add(reach, to.x),
        to.y,
        to.x,
        to.y,
    );
    EdgeGeometry {
        path,
        from,
        from_side,
        to,
        to_side,
    }
}
