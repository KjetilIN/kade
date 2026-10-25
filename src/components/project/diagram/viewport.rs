//! The diagram's camera: pan and zoom, mapping between screen and diagram
//! coordinates, and what a drag on the canvas means.

use crate::state::diagram::{Point, CARD_WIDTH};

pub const MIN_ZOOM: f64 = 0.2;
pub const MAX_ZOOM: f64 = 2.0;
/// Zoom factor of one zoom-in/out button press.
pub const ZOOM_STEP: f64 = 1.2;
/// Space kept around the diagram when it's fitted to the view, in px.
const FIT_PADDING: f64 = 32.0;
/// Pointer travel (screen px) below which a press counts as a click.
const CLICK_SLOP: f64 = 3.0;
/// Spacing of the background dot grid at 100% zoom, in px.
pub const GRID_SIZE: f64 = 20.0;
/// How strongly a ctrl/cmd-scroll zooms, per pixel of scroll.
const WHEEL_ZOOM_RATE: f64 = 0.01;

/// The canvas's place and size on screen, in client px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl Viewport {
    /// `client` (a client-px point) relative to the canvas's top-left.
    pub fn relative(self, client: Point) -> Point {
        Point {
            x: client.x - self.left,
            y: client.y - self.top,
        }
    }

    /// The canvas's middle, relative to its top-left.
    pub fn center(self) -> Point {
        Point {
            x: self.width / 2.0,
            y: self.height / 2.0,
        }
    }
}

/// What a press on the diagram turned into.
#[derive(Debug, Clone, PartialEq)]
pub enum Drag {
    Card {
        key: String,
        start: Point,
        origin: Point,
        moved: bool,
        shift: bool,
    },
    Pan {
        start: Point,
        origin: Point,
        moved: bool,
    },
    /// Shift-drag on the background: a selection rectangle, in client px.
    Lasso { start: Point, current: Point },
}

pub const fn client_point(point: dioxus::html::geometry::ClientPoint) -> Point {
    Point {
        x: point.x,
        y: point.y,
    }
}

pub const fn clamp_zoom(zoom: f64) -> f64 {
    zoom.clamp(MIN_ZOOM, MAX_ZOOM)
}

/// Whether a press that started at `start` and is now at `at` has become a
/// drag (or already was one).
pub fn has_moved(start: Point, at: Point, moved: bool) -> bool {
    moved || (at.x - start.x).hypot(at.y - start.y) > CLICK_SLOP
}

/// The zoom factor for a ctrl/cmd-scroll of `delta_y` px.
pub fn wheel_zoom_factor(delta_y: f64) -> f64 {
    (-delta_y * WHEEL_ZOOM_RATE).exp()
}

/// Pan/zoom that frames `bounds` (top-left, bottom-right in diagram space)
/// inside the viewport, never zooming in past 100%.
pub fn fit_view(bounds: (Point, Point), viewport: Viewport) -> (Point, f64) {
    let (min, max) = bounds;
    let width = (max.x - min.x).max(1.0);
    let height = (max.y - min.y).max(1.0);
    let zoom = clamp_zoom(
        (2.0f64.mul_add(-FIT_PADDING, viewport.width) / width)
            .min(2.0f64.mul_add(-FIT_PADDING, viewport.height) / height)
            .min(1.0),
    );
    let pan = Point {
        x: min
            .x
            .mul_add(-zoom, width.mul_add(-zoom, viewport.width) / 2.0),
        y: min
            .y
            .mul_add(-zoom, height.mul_add(-zoom, viewport.height) / 2.0),
    };
    (pan, zoom)
}

/// Zooms keeping the diagram point under `anchor` (viewport-relative) fixed.
pub fn zoom_at(pan: Point, zoom: f64, new_zoom: f64, anchor: Point) -> Point {
    let new_zoom = clamp_zoom(new_zoom);
    let world_x = (anchor.x - pan.x) / zoom;
    let world_y = (anchor.y - pan.y) / zoom;
    Point {
        x: world_x.mul_add(-new_zoom, anchor.x),
        y: world_y.mul_add(-new_zoom, anchor.y),
    }
}

/// A viewport-relative screen point in diagram coordinates.
pub fn to_world(screen: Point, pan: Point, zoom: f64) -> Point {
    Point {
        x: (screen.x - pan.x) / zoom,
        y: (screen.y - pan.y) / zoom,
    }
}

/// Cards (key, top-left, height) that overlap the rectangle spanned by `a`
/// and `b`, both in diagram coordinates.
pub fn cards_in_rect(a: Point, b: Point, cards: &[(String, Point, f64)]) -> Vec<String> {
    let (left, right) = (a.x.min(b.x), a.x.max(b.x));
    let (top, bottom) = (a.y.min(b.y), a.y.max(b.y));
    cards
        .iter()
        .filter(|(_, p, height)| {
            p.x < right && p.x + CARD_WIDTH > left && p.y < bottom && p.y + height > top
        })
        .map(|(key, _, _)| key.clone())
        .collect()
}

/// The lasso's rectangle as `(left, top, width, height)` relative to the
/// canvas, for a drag from `start` to `current` (client px).
pub fn lasso_rect(start: Point, current: Point, viewport: Viewport) -> (f64, f64, f64, f64) {
    (
        start.x.min(current.x) - viewport.left,
        start.y.min(current.y) - viewport.top,
        (start.x - current.x).abs(),
        (start.y - current.y).abs(),
    )
}

#[cfg(test)]
#[allow(clippy::float_cmp)]
mod tests {
    use super::*;

    const VIEW: Viewport = Viewport {
        left: 0.0,
        top: 0.0,
        width: 1000.0,
        height: 600.0,
    };

    #[test]
    fn fit_centres_small_diagrams_without_zooming_in() {
        let bounds = (Point { x: 0.0, y: 0.0 }, Point { x: 200.0, y: 100.0 });
        let (pan, zoom) = fit_view(bounds, VIEW);
        assert_eq!(zoom, 1.0);
        assert_eq!(pan, Point { x: 400.0, y: 250.0 });
    }

    #[test]
    fn fit_zooms_out_to_frame_large_diagrams() {
        let bounds = (
            Point { x: 100.0, y: 0.0 },
            Point {
                x: 2100.0,
                y: 500.0,
            },
        );
        let (pan, zoom) = fit_view(bounds, VIEW);
        assert!(zoom < 1.0);
        assert!(2100.0f64.mul_add(zoom, pan.x) <= VIEW.width);
        assert!(100.0f64.mul_add(zoom, pan.x) >= 0.0);
    }

    #[test]
    fn fit_never_zooms_out_past_the_minimum() {
        let bounds = (Point { x: 0.0, y: 0.0 }, Point { x: 1e9, y: 1e9 });
        assert_eq!(fit_view(bounds, VIEW).1, MIN_ZOOM);
    }

    #[test]
    fn zoom_keeps_the_anchor_point_fixed() {
        let pan = Point { x: 50.0, y: 20.0 };
        let anchor = Point { x: 300.0, y: 200.0 };
        let new_pan = zoom_at(pan, 1.0, 1.5, anchor);
        let world_before = ((anchor.x - pan.x) / 1.0, (anchor.y - pan.y) / 1.0);
        let world_after = ((anchor.x - new_pan.x) / 1.5, (anchor.y - new_pan.y) / 1.5);
        assert!((world_before.0 - world_after.0).abs() < 1e-9);
        assert!((world_before.1 - world_after.1).abs() < 1e-9);
    }

    #[test]
    fn zoom_is_clamped() {
        assert_eq!(clamp_zoom(10.0), MAX_ZOOM);
        assert_eq!(clamp_zoom(0.01), MIN_ZOOM);
    }

    #[test]
    fn the_lasso_catches_cards_it_overlaps_in_either_drag_direction() {
        let cards = vec![
            ("a".to_string(), Point { x: 0.0, y: 0.0 }, 100.0),
            ("b".to_string(), Point { x: 400.0, y: 0.0 }, 100.0),
            ("c".to_string(), Point { x: 0.0, y: 300.0 }, 100.0),
        ];
        let caught = cards_in_rect(
            Point { x: 500.0, y: 50.0 },
            Point { x: 200.0, y: -10.0 },
            &cards,
        );
        assert_eq!(caught, ["a", "b"]);
        assert!(cards_in_rect(
            Point { x: 260.0, y: 150.0 },
            Point { x: 300.0, y: 200.0 },
            &cards
        )
        .is_empty());
    }

    #[test]
    fn screen_points_map_back_to_diagram_space() {
        let world = to_world(Point { x: 150.0, y: 70.0 }, Point { x: 50.0, y: 20.0 }, 2.0);
        assert_eq!(world, Point { x: 50.0, y: 25.0 });
    }

    #[test]
    fn small_movements_are_still_a_click() {
        let start = Point { x: 10.0, y: 10.0 };
        assert!(!has_moved(start, Point { x: 12.0, y: 12.0 }, false));
        assert!(has_moved(start, Point { x: 14.0, y: 10.0 }, false));
        assert!(has_moved(start, start, true), "a drag stays a drag");
    }

    #[test]
    fn scrolling_up_zooms_in_and_down_zooms_out() {
        assert!(wheel_zoom_factor(-100.0) > 1.0);
        assert!(wheel_zoom_factor(100.0) < 1.0);
        assert_eq!(wheel_zoom_factor(0.0), 1.0);
    }

    #[test]
    fn the_lasso_rectangle_is_relative_to_the_canvas() {
        let view = Viewport {
            left: 100.0,
            top: 50.0,
            ..VIEW
        };
        let rect = lasso_rect(
            Point { x: 300.0, y: 80.0 },
            Point { x: 200.0, y: 180.0 },
            view,
        );
        assert_eq!(rect, (100.0, 30.0, 100.0, 100.0));
    }

    #[test]
    fn viewport_points_are_relative_to_its_corner() {
        let view = Viewport {
            left: 100.0,
            top: 50.0,
            ..VIEW
        };
        assert_eq!(
            view.relative(Point { x: 150.0, y: 60.0 }),
            Point { x: 50.0, y: 10.0 }
        );
        assert_eq!(view.center(), Point { x: 500.0, y: 300.0 });
    }
}
