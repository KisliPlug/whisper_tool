//! Calculations with regions of the desktop.

use tool_core::screen::Rect;

/// Below this the user has not marked anything, for example with a double click.
const SHORTEST_SIDE: u32 = 5;

/// A pixel of the virtual desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// The visible part of something, in pixels from the top left corner of the picture that shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PicturePart {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

/// The region between two corners, which can lie in any direction from each other.
///
/// The column and the row of the far corner do not belong to it. `None` means that it is too small.
pub fn region_between(first: Point, second: Point) -> Option<Rect> {
    let width = first.x.abs_diff(second.x);
    let height = first.y.abs_diff(second.y);
    (width >= SHORTEST_SIDE && height >= SHORTEST_SIDE).then(|| Rect {
        x: first.x.min(second.x),
        y: first.y.min(second.y),
        width,
        height,
    })
}

/// What a picture of `area` shows of `region`, or `None` if that is nothing.
pub fn visible_part(area: Rect, region: Rect) -> Option<PicturePart> {
    let (left, width) = overlap((area.x, area.width), (region.x, region.width))?;
    let (top, height) = overlap((area.y, area.height), (region.y, region.height))?;
    Some(PicturePart { left, top, width, height })
}

/// The common part of two stretches of a line, both given as start and length. The start of the result
/// is counted from the start of `outer`.
fn overlap(outer: (i32, u32), inner: (i32, u32)) -> Option<(u32, u32)> {
    let offset = i64::from(inner.0) - i64::from(outer.0);
    let start = offset.max(0);
    let end = (offset + i64::from(inner.1)).min(i64::from(outer.1));
    if start >= end {
        return None;
    }
    Some((u32::try_from(start).ok()?, u32::try_from(end - start).ok()?))
}

/// Four strips that touch a region from outside: above, below, left and right of it.
pub fn strips_around(region: Rect, thickness: u32) -> [Rect; 4] {
    let left = region.x.saturating_sub_unsigned(thickness);
    let top = region.y.saturating_sub_unsigned(thickness);
    let right = region.x.saturating_add_unsigned(region.width);
    let bottom = region.y.saturating_add_unsigned(region.height);
    let width = region.width.saturating_add(2 * thickness);
    [
        Rect { x: left, y: top, width, height: thickness },
        Rect { x: left, y: bottom, width, height: thickness },
        Rect { x: left, y: region.y, width: thickness, height: region.height },
        Rect { x: right, y: region.y, width: thickness, height: region.height },
    ]
}

/// The four sides of a rectangle drawn from corner to corner with a pen of this width.
///
/// The pen is centered on the pixels of the corners. The sides overlap at the corners.
pub fn sides_of_outline(first: Point, second: Point, pen: u32) -> [Rect; 4] {
    let before = pen / 2;
    let left = first.x.min(second.x).saturating_sub_unsigned(before);
    let right = first.x.max(second.x).saturating_sub_unsigned(before);
    let top = first.y.min(second.y).saturating_sub_unsigned(before);
    let bottom = first.y.max(second.y).saturating_sub_unsigned(before);
    let width = first.x.abs_diff(second.x).saturating_add(pen);
    let height = first.y.abs_diff(second.y).saturating_add(pen);
    [
        Rect { x: left, y: top, width, height: pen },
        Rect { x: left, y: bottom, width, height: pen },
        Rect { x: left, y: top, width: pen, height },
        Rect { x: right, y: top, width: pen, height },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A desktop whose origin is not its top left corner.
    const DESKTOP: Rect = Rect { x: -1920, y: -50, width: 4480, height: 1650 };

    #[test]
    fn picture_shows_the_whole_of_a_region_inside() {
        let region = Rect { x: -20, y: 0, width: 100, height: 30 };
        let expected = PicturePart { left: 1900, top: 50, width: 100, height: 30 };
        assert_eq!(visible_part(DESKTOP, region), Some(expected));
    }

    #[test]
    fn picture_shows_only_the_inner_part_of_a_region_at_the_edge() {
        let before = Rect { x: -1930, y: -70, width: 100, height: 100 };
        let expected = PicturePart { left: 0, top: 0, width: 90, height: 80 };
        assert_eq!(visible_part(DESKTOP, before), Some(expected));
        let behind = Rect { x: 2550, y: 1590, width: 100, height: 100 };
        let expected = PicturePart { left: 4470, top: 1640, width: 10, height: 10 };
        assert_eq!(visible_part(DESKTOP, behind), Some(expected));
    }

    #[test]
    fn picture_shows_nothing_of_a_region_outside() {
        for (x, y) in [(-2020, 0), (2560, 0), (0, -150), (0, 1600)] {
            assert_eq!(visible_part(DESKTOP, Rect { x, y, width: 100, height: 100 }), None, "{x}, {y}");
        }
    }

    #[test]
    fn extreme_regions_do_not_overflow() {
        let everything = Rect { x: i32::MIN, y: i32::MIN, width: u32::MAX, height: u32::MAX };
        let expected = PicturePart { left: 0, top: 0, width: 4480, height: 1650 };
        assert_eq!(visible_part(DESKTOP, everything), Some(expected));
    }

    #[test]
    fn outline_is_centered_on_the_corners() {
        let (first, second) = (Point { x: 30, y: 10 }, Point { x: 20, y: 40 });
        let [above, below, left, right] = sides_of_outline(first, second, 9);
        assert_eq!(above, Rect { x: 16, y: 6, width: 19, height: 9 });
        assert_eq!(below, Rect { x: 16, y: 36, width: 19, height: 9 });
        assert_eq!(left, Rect { x: 16, y: 6, width: 9, height: 39 });
        assert_eq!(right, Rect { x: 26, y: 6, width: 9, height: 39 });
    }

    #[test]
    fn outline_of_one_point_is_a_dot() {
        let corner = Point { x: -7, y: 3 };
        for side in sides_of_outline(corner, corner, 4) {
            assert_eq!(side, Rect { x: -9, y: 1, width: 4, height: 4 });
        }
    }
}
