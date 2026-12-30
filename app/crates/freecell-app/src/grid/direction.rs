//! The direction a sheet is laid out in: left to right, or **right to left** (column A at the right
//! edge, the row numbers on the right, the columns going leftwards), as a reader of Hebrew or
//! Arabic expects a sheet.
//!
//! The grid does all of its geometry in one set of coordinates, in which x grows with the column
//! number. A right-to-left view is that same geometry mirrored at the two places where it meets
//! the screen:
//!
//! - **drawing**: an element is placed at its distance from the *start* edge of its parent
//!   ([`Sided::start_at`]), which is the left edge, or the right edge in a right-to-left view. Because
//!   that distance is measured inside the parent, clipped layers nested in one another (the freeze
//!   panes, the header strips) mirror correctly with no knowledge of their widths;
//! - **the pointer**: the x of a mouse event is measured from the same start edge
//!   (`GridView::event_local`), so hit-testing, dragging and resizing need no change.
//!
//! The direction is the [`GridView`](super::GridView)'s own; while a view builds its elements it
//! is also kept here, for the free functions that build them.

use std::cell::Cell;

use gpui::{px, Styled};

use freecell_core::Align;

thread_local! {
    /// The direction of the grid view whose elements are being built on this thread.
    static RIGHT_TO_LEFT: Cell<bool> = const { Cell::new(false) };
}

/// Sets the direction the elements built from now on are laid out in. Called by a grid view at
/// the start of each of its builds.
pub(super) fn set_right_to_left(on: bool) {
    RIGHT_TO_LEFT.with(|direction| direction.set(on));
}

/// Whether the elements being built are laid out right to left.
pub(super) fn right_to_left() -> bool {
    RIGHT_TO_LEFT.with(|direction| direction.get())
}

/// Placement by the start and the end side of the layout direction, in place of left and right.
pub(super) trait Sided: Styled {
    /// Places an absolutely positioned element `x` px from the start edge of its parent: its left
    /// edge that far from the parent's left edge, or in a right-to-left view its right edge that
    /// far from the parent's right edge.
    fn start_at(self, x: f32) -> Self {
        if right_to_left() {
            self.right(px(x))
        } else {
            self.left(px(x))
        }
    }

    /// A 1 px border on the side the next column is on.
    fn border_end_1(self) -> Self {
        if right_to_left() {
            self.border_l_1()
        } else {
            self.border_r_1()
        }
    }
}

impl<T: Styled> Sided for T {}

/// The other side: left for right and right for left; the center stays.
pub(super) fn opposite(align: Align) -> Align {
    match align {
        Align::Left => Align::Right,
        Align::Center => Align::Center,
        Align::Right => Align::Left,
    }
}

/// `align` — a side of the screen — as a side in the grid's own coordinates, where x grows with
/// the column number: the same side, or the opposite one in a right-to-left view.
pub(super) fn in_columns(align: Align) -> Align {
    if right_to_left() {
        opposite(align)
    } else {
        align
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_right_to_left_view_swaps_the_sides() {
        assert_eq!(in_columns(Align::Left), Align::Left);
        set_right_to_left(true);
        assert_eq!(in_columns(Align::Left), Align::Right);
        assert_eq!(in_columns(Align::Right), Align::Left);
        assert_eq!(in_columns(Align::Center), Align::Center);
        set_right_to_left(false);
        assert_eq!(in_columns(Align::Right), Align::Right);
    }
}
