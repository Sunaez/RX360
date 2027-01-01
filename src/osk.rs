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
    Done,
}

/// Bottom row, with the first column and width of each key.
const BOTTOM: [(Key, usize, usize); 5] =
    [(Key::Caps, 0, 1), (Key::Symbols, 1, 2), (Key::Space, 3, 3), (Key::Delete, 6, 2), (Key::Done, 8, 2)];

#[derive(Clone, Default)]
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
            Key::Done => "Done".into(),
        }
    }
}

impl State {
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
            Action::Options => return self.press(Key::Done, now),
            Action::Caps => return self.press(Key::Caps, now),
            Action::Symbols | Action::JumpBack | Action::JumpNext => return self.press(Key::Symbols, now),
            Action::Back => {
                (self.osk, self.entry) = (None, None);
                return self.play(Sound::Back);
            }
            Action::PrevTab | Action::NextTab | Action::Guide | Action::Power => return,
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
            Key::Done => return self.submit_text(now),
        }
        self.play(Sound::Focus);
    }

    /// Finish typing: search for it, or use it as a name.
    pub fn submit_text(&mut self, now: f64) {
        if self.entry.is_some() {
            return self.finish_entry(now);
        }
        self.osk = None;
        self.picker_search(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Effect, Layout, Settings};

    /// Typing a new gamertag.
    fn typing(text: &str) -> State {
        let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
        s.open_entry(crate::lists::EntryFor::Gamertag, text.into(), 1.0);
        s
    }

    #[test]
    fn a_name_can_be_typed_with_only_a_controller() {
        let mut s = typing("");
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
        assert_eq!(s.entry.as_ref().unwrap().text, "qp P)");
        s.input(Action::Options, 4.0); // Start: done
        assert!(s.osk.is_none() && s.entry.is_none());
        assert_eq!(s.settings.gamertag, "qp P)");
        assert!(s.take_effects().contains(&Effect::SaveSettings));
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
    fn b_leaves_the_name_as_it_was() {
        let mut s = typing("Me");
        s.type_char('x');
        s.input(Action::Back, 3.0);
        assert!(s.osk.is_none() && s.entry.is_none() && s.settings.gamertag.is_empty());
    }
}
