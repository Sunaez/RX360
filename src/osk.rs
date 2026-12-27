//! The on-screen keyboard, so searching works from the sofa.
use crate::{
    audio::Sound,
    state::{Action, State},
};

const LETTERS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm,.-"];
const SYMBOLS: [&str; 4] = ["1234567890", "!@#$%^&*()", "_+=/\\:;\"?~", "[]{}<>|&.-"];
pub const COLS: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Char(char),
    Caps,
    Symbols,
    Space,
    Delete,
    Search,
}

/// Bottom row, with the first column and width of each key.
const BOTTOM: [(Key, usize, usize); 5] =
    [(Key::Caps, 0, 1), (Key::Symbols, 1, 2), (Key::Space, 3, 3), (Key::Delete, 6, 2), (Key::Search, 8, 2)];

#[derive(Default)]
pub struct Osk {
    pub row: usize,
    /// Column out of ten, kept when passing through the wide keys.
    pub col: usize,
    pub caps: bool,
    pub symbols: bool,
    pub opened: f64,
}

impl Osk {
    /// Every key with its place: row, first column, width.
    pub fn keys(&self) -> impl Iterator<Item = (Key, usize, usize, usize)> + '_ {
        let rows = if self.symbols { SYMBOLS } else { LETTERS };
        let chars = rows.into_iter().enumerate().flat_map(move |(r, s)| {
            s.chars().enumerate().map(move |(c, ch)| (Key::Char(if self.caps { ch.to_ascii_uppercase() } else { ch }), r, c, 1))
        });
        chars.chain(BOTTOM.into_iter().map(|(k, c, w)| (k, 4, c, w)))
    }
    pub fn at(&self, row: usize, col: usize) -> Option<(Key, usize, usize, usize)> {
        self.keys().find(|k| k.1 == row && (k.2..k.2 + k.3).contains(&col))
    }
    pub fn label(k: Key) -> String {
        match k {
            Key::Char(c) => c.to_string(),
            Key::Caps => "Aa".into(),
            Key::Symbols => "&#?".into(),
            Key::Space => "Space".into(),
            Key::Delete => "Delete".into(),
            Key::Search => "Search".into(),
        }
    }
}

impl State {
    pub fn open_osk(&mut self, now: f64) {
        if self.typing() && self.osk.is_none() {
            self.osk = Some(Osk { row: 1, opened: now, ..Default::default() });
            self.play(Sound::Select);
        }
    }

    pub fn osk_point(&mut self, row: usize, col: usize) {
        if let Some(o) = &mut self.osk
            && o.at(o.row, o.col).map(|k| k.0) != o.at(row, col).map(|k| k.0)
        {
            (o.row, o.col) = (row, col);
            self.play(Sound::Focus);
        }
    }

    pub(crate) fn osk_input(&mut self, a: Action, now: f64) {
        let Some(o) = &mut self.osk else { return };
        let (row, col) = (o.row, o.col);
        match a {
            Action::Up => o.row = (row + 4) % 5,
            Action::Down => o.row = (row + 1) % 5,
            // Step over the whole key, and round the ends.
            Action::Left => o.col = o.at(row, col).map_or(0, |k| (k.2 + COLS - 1) % COLS),
            Action::Right => o.col = o.at(row, col).map_or(0, |k| (k.2 + k.3) % COLS),
            Action::Activate => {
                if let Some((k, ..)) = o.at(row, col) {
                    self.press(k, now);
                }
                return;
            }
            Action::Details => return self.press(Key::Delete, now),
            Action::Search => return self.press(Key::Space, now),
            Action::Options => return self.press(Key::Search, now),
            Action::Caps => return self.press(Key::Caps, now),
            Action::Symbols | Action::JumpBack | Action::JumpNext => return self.press(Key::Symbols, now),
            Action::Back => {
                self.osk = None;
                return self.play(Sound::Back);
            }
            Action::PrevTab | Action::NextTab | Action::Guide => return,
        }
        self.play(Sound::Focus);
    }

    fn press(&mut self, k: Key, now: f64) {
        let Some(o) = &mut self.osk else { return };
        match k {
            Key::Caps => o.caps = !o.caps,
            Key::Symbols => o.symbols = !o.symbols,
            Key::Char(c) => self.type_char(c),
            Key::Space => self.type_char(' '),
            Key::Delete => self.delete_char(),
            Key::Search => return self.submit_search(now),
        }
        self.play(Sound::Focus);
    }

    /// Search for what was typed, and put the keyboard away if there was something.
    pub fn submit_search(&mut self, now: f64) {
        if self.picker.is_some() {
            self.osk = None;
            return self.picker_search(now);
        }
        if !self.query.trim().is_empty() {
            self.osk = None;
        }
        self.activate(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Effect, Layout, Settings};

    #[test]
    fn a_search_can_be_typed_with_only_a_controller() {
        let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
        s.input(Action::Search, 1.0);
        s.tick(2.0);
        s.open_osk(2.0);
        s.input(Action::Activate, 3.0); // q
        s.input(Action::Left, 3.0); // round to p
        s.input(Action::Activate, 3.0);
        s.input(Action::Search, 3.0); // Y: space
        s.input(Action::Caps, 3.0);
        s.input(Action::Activate, 3.0); // P
        s.input(Action::JumpBack, 3.0); // symbols
        s.input(Action::Activate, 3.0); // )
        s.input(Action::Activate, 3.0);
        s.input(Action::Details, 3.0); // X: delete one
        assert_eq!(s.query, "qp P)");
        s.take_effects();
        s.input(Action::Options, 4.0); // Start: search
        assert!(s.osk.is_none());
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::Open { target, .. } if target.ends_with("q=qp+P%29"))));
    }

    #[test]
    fn every_key_can_be_reached_and_the_grid_has_no_holes() {
        for symbols in [false, true] {
            let o = Osk { symbols, ..Default::default() };
            for r in 0..5 {
                for c in 0..COLS {
                    assert!(o.at(r, c).is_some(), "hole at {r},{c}");
                }
            }
        }
    }

    #[test]
    fn b_closes_only_the_keyboard() {
        let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
        s.input(Action::Search, 1.0);
        s.tick(2.0);
        s.open_osk(2.0);
        s.input(Action::Back, 3.0);
        assert!(s.osk.is_none() && s.tab == 0);
    }
}
