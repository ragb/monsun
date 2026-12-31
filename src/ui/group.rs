//! Buttons that go together: one stop for `Tab`, with the arrows between them.

use wxdragon::prelude::*;

/// Where a key goes from the button the user is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Left,
    Right,
    Up,
    Down,
    /// The ends of the row.
    RowStart,
    RowEnd,
    First,
    Last,
}

impl Move {
    pub fn of(key: &wxdragon::event::KeyboardEvent) -> Option<Self> {
        if key.alt_down() || key.shift_down() {
            return None;
        }
        Some(match (key.get_key_code()?, key.control_down()) {
            (WXK_LEFT, false) => Self::Left,
            (WXK_RIGHT, false) => Self::Right,
            (WXK_UP, false) => Self::Up,
            (WXK_DOWN, false) => Self::Down,
            (WXK_HOME, false) => Self::RowStart,
            (WXK_END, false) => Self::RowEnd,
            (WXK_HOME, true) => Self::First,
            (WXK_END, true) => Self::Last,
            _ => return None,
        })
    }

    /// The button to go to from `at`, with all of them as they are on the screen: their left
    /// and top edges, in reading order.
    fn target(self, at: usize, places: &[(i32, i32)]) -> usize {
        let last = places.len() - 1;
        let (x, y) = places[at];
        // The nearest one in the row next to this one, on the side where `after` holds.
        let across = |after: fn(i32, i32) -> bool| {
            let rows = places.iter().map(|p| p.1).filter(|other| after(*other, y));
            let row = rows.min_by_key(|other| (other - y).abs())?;
            let in_row = (0..=last).filter(|i| places[*i].1 == row);
            in_row.min_by_key(|i| (places[*i].0 - x).abs())
        };
        match self {
            Self::Left => at.saturating_sub(1),
            Self::Right => (at + 1).min(last),
            Self::Up => across(|other, y| other < y).unwrap_or(at),
            Self::Down => across(|other, y| other > y).unwrap_or(at),
            Self::RowStart => (0..=at).find(|i| places[*i].1 == y).unwrap_or(at),
            Self::RowEnd => (at..=last).rev().find(|i| places[*i].1 == y).unwrap_or(at),
            Self::First => 0,
            Self::Last => last,
        }
    }

    /// Goes from button `at` of `buttons` to another, and gives that one.
    pub fn go(self, at: usize, buttons: &[&dyn WxWidget]) -> usize {
        if buttons.is_empty() {
            return 0;
        }
        let places: Vec<_> = buttons
            .iter()
            .map(|b| {
                let corner = b.client_to_screen(Point::new(0, 0));
                (corner.x, corner.y)
            })
            .collect();
        let to = self.target(at.min(places.len() - 1), &places);
        if to != at {
            buttons[to].set_focus();
        }
        to
    }
}

/// Whether `key` is `Tab`, and which way it goes.
pub fn tab(key: &wxdragon::event::KeyboardEvent) -> Option<bool> {
    let plain = !key.control_down() && !key.alt_down();
    (key.get_key_code() == Some(WXK_TAB) && plain).then(|| !key.shift_down())
}

#[cfg(test)]
mod tests {
    use super::Move::*;

    #[test]
    fn the_arrows_go_where_the_eye_does() {
        // Two rows of a shelf, and a shorter shelf under them.
        let places = [
            (0, 0),
            (100, 0),
            (200, 0),
            (0, 150),
            (100, 150),
            (0, 400),
            (100, 400),
        ];
        let go = |m: super::Move, at| m.target(at, &places);
        assert_eq!((go(Left, 0), go(Right, 2), go(Right, 6)), (0, 3, 6));
        assert_eq!((go(Down, 1), go(Down, 2), go(Down, 4)), (4, 4, 6));
        assert_eq!((go(Up, 5), go(Up, 1), go(Down, 6)), (3, 1, 6));
        assert_eq!((go(RowStart, 4), go(RowEnd, 0)), (3, 2));
        assert_eq!((go(First, 4), go(Last, 4)), (0, 6));
    }
}
