use windows::Win32::Foundation::RECT;

use crate::{Position, WindowsEdge};

#[derive(Debug)]
pub(crate) struct Display {
    pub(crate) number: Option<u32>,
    pub(crate) bounds: RECT,
}

fn is_within_dp_region(point: (i32, i32), display: &RECT) -> bool {
    [
        Position::Left,
        Position::Right,
        Position::Top,
        Position::Bottom,
    ]
    .iter()
    .all(|&pos| is_within_dp_boundary(point, display, pos))
}

fn is_within_dp_boundary(point: (i32, i32), display: &RECT, pos: Position) -> bool {
    let (x, y) = point;
    match pos {
        Position::Left => display.left <= x,
        Position::Right => display.right > x,
        Position::Top => display.top <= y,
        Position::Bottom => display.bottom > y,
    }
}

/// returns whether the given position is within the display bounds with respect to the given
/// barrier position
///
/// # Arguments
///
/// * `x`:
/// * `y`:
/// * `displays`:
/// * `pos`:
///
/// returns: bool
///
fn in_bounds(point: (i32, i32), displays: &[Display], pos: Position) -> bool {
    displays
        .iter()
        .any(|d| is_within_dp_boundary(point, &d.bounds, pos))
}

fn in_display_region(point: (i32, i32), displays: &[Display]) -> bool {
    displays
        .iter()
        .any(|d| is_within_dp_region(point, &d.bounds))
}

fn moved_across_boundary(
    prev_pos: (i32, i32),
    curr_pos: (i32, i32),
    displays: &[Display],
    pos: Position,
) -> bool {
    /* was within bounds, but is not anymore */
    in_display_region(prev_pos, displays) && !in_bounds(curr_pos, displays, pos)
}

pub(crate) fn entered_barrier(
    prev_pos: (i32, i32),
    curr_pos: (i32, i32),
    displays: &[Display],
) -> Option<Position> {
    [
        Position::Left,
        Position::Right,
        Position::Top,
        Position::Bottom,
    ]
    .into_iter()
    .find(|&pos| moved_across_boundary(prev_pos, curr_pos, displays, pos))
}

/// Locate the first monitor boundary crossed by the pointer. A crossing into an adjacent
/// Windows monitor stays local, even if a large movement ends outside that monitor.
pub(crate) fn entered_mapped_edge(
    prev: (i32, i32),
    curr: (i32, i32),
    displays: &[Display],
    edges: &[WindowsEdge],
) -> Option<WindowsEdge> {
    if in_display_region(curr, displays) {
        return None;
    }
    let display = displays
        .iter()
        .find(|d| is_within_dp_region(prev, &d.bounds))?;
    let number = display.number?;
    let bounds = &display.bounds;
    let direction_x = f64::from(curr.0) - f64::from(prev.0);
    let direction_y = f64::from(curr.1) - f64::from(prev.1);
    let (side, progress) = [
        (Position::Left, bounds.left, prev.0, direction_x),
        (Position::Right, bounds.right, prev.0, direction_x),
        (Position::Top, bounds.top, prev.1, direction_y),
        (Position::Bottom, bounds.bottom, prev.1, direction_y),
    ]
    .into_iter()
    .filter(|&(side, ..)| !is_within_dp_boundary(curr, bounds, side))
    .map(|(side, edge, origin, delta)| (side, (f64::from(edge) - f64::from(origin)) / delta))
    .min_by(|(_, a), (_, b)| a.total_cmp(b))?;

    let x = (f64::from(prev.0) + direction_x * progress).floor() as i32;
    let y = (f64::from(prev.1) + direction_y * progress).floor() as i32;
    let x = x.clamp(bounds.left, bounds.right - 1);
    let y = y.clamp(bounds.top, bounds.bottom - 1);
    let next_pixel = match side {
        Position::Left => (bounds.left - 1, y),
        Position::Right => (bounds.right, y),
        Position::Top => (x, bounds.top - 1),
        Position::Bottom => (x, bounds.bottom),
    };
    if in_display_region(next_pixel, displays) {
        return None;
    }
    edges
        .iter()
        .copied()
        .find(|e| e.display == number && e.edge == side)
}

///
/// clamp point to display bounds
///
/// # Arguments
///
/// * `prev_point`: coordinates, the cursor was before entering, within bounds of a display
/// * `entry_point`: point to clamp
///
/// returns: (i32, i32), the corrected entry point
///
pub(crate) fn clamp_to_display_bounds(
    display_regions: &[Display],
    prev_point: (i32, i32),
    point: (i32, i32),
) -> (i32, i32) {
    /* find display where movement came from */
    let display = display_regions
        .iter()
        .find(|d| is_within_dp_region(prev_point, &d.bounds))
        .map(|d| &d.bounds)
        .unwrap();

    /* clamp to bounds (inclusive) */
    let (x, y) = point;
    let (min_x, max_x) = (display.left, display.right - 1);
    let (min_y, max_y) = (display.top, display.bottom - 1);
    (x.clamp(min_x, max_x), y.clamp(min_y, max_y))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> ([Display; 2], [WindowsEdge; 2]) {
        let displays = [
            Display {
                number: Some(1),
                bounds: RECT {
                    left: -2560,
                    top: 1362,
                    right: 0,
                    bottom: 2962,
                },
            },
            Display {
                number: Some(2),
                bounds: RECT {
                    left: 0,
                    top: 0,
                    right: 2560,
                    bottom: 1440,
                },
            },
        ];
        let edges = [
            WindowsEdge {
                display: 1,
                edge: Position::Right,
                client_position: Position::Right,
            },
            WindowsEdge {
                display: 2,
                edge: Position::Bottom,
                client_position: Position::Right,
            },
        ];
        (displays, edges)
    }

    #[test]
    fn routes_both_exposed_edges_to_one_client() {
        let (displays, edges) = layout();
        assert_eq!(
            entered_mapped_edge((-1, 1800), (0, 1800), &displays, &edges),
            Some(edges[0])
        );
        assert_eq!(
            entered_mapped_edge((1200, 1439), (1200, 1440), &displays, &edges),
            Some(edges[1])
        );
    }

    #[test]
    fn keeps_adjacent_windows_monitors_and_unmapped_edges_local() {
        let (displays, edges) = layout();
        assert_eq!(
            entered_mapped_edge((-1, 1400), (1, 1400), &displays, &edges),
            None
        );
        assert_eq!(
            entered_mapped_edge((-1, 1400), (2600, 1400), &displays, &edges),
            None
        );
        assert_eq!(
            entered_mapped_edge((2559, 720), (2560, 720), &displays, &edges),
            None
        );
        assert_eq!(
            entered_barrier((2559, 720), (2560, 720), &displays),
            Some(Position::Right)
        );
    }
}
