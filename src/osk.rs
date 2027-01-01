//! The on-screen keyboard, so searching works from the sofa. As on the Xbox 360, the letters are in
//! the middle, and on either side are the keys that also have a button, with that button on them.
use crate::{
    audio::Sound,
    state::{Action, State},
};

const LETTERS: [&str; ROWS] = ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm,.-"];
const SYMBOLS: [&str; ROWS] = ["1234567890", "!@#$%^&*()", "_+=/\\:;\"?~", "[]{}<>|&.-"];
pub const ROWS: usize = 4;
/// The first and the last are the keys at the sides.
pub const COLS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Char(char),
    Caps,
    Symbols,
    Space,
    Delete,
    Done,
}

/// The keys at the sides: the first row of each, its column, and how many rows it is high.
const SIDES: [(Key, usize, usize, usize); 5] =
    [(Key::Caps, 0, 0, 2), (Key::Symbols, 2, 0, 2), (Key::Delete, 0, COLS - 1, 1), (Key::Space, 1, COLS - 1, 1), (Key::Done, 2, COLS - 1, 2)];

#[derive(Clone)]
pub struct Osk {
    /// Kept when passing through the high keys at the sides.
    pub row: usize,
    pub col: usize,
    pub caps: bool,
    pub symbols: bool,
    pub opened: f64,
}

impl Key {
    /// The button that does the same wherever the focus is, as on the console. A presses it as well.
    pub fn button(self) -> Option<&'static str> {
        match self {
            Key::Char(_) => None,
            Key::Caps => Some("LS"),
            Key::Symbols => Some("LT"),
            Key::Space => Some("Y"),
            Key::Delete => Some("X"),
            Key::Done => Some("Start"),
        }
    }
    pub fn label(self) -> String {
        match self {
            Key::Char(c) => c.to_string(),
            Key::Caps => "Caps".into(),
            Key::Symbols => "Symbols".into(),
            Key::Space => "Space".into(),
            Key::Delete => "Backspace".into(),
            Key::Done => "Done".into(),
        }
    }
}

impl Osk {
    /// It starts at the first letter.
    pub fn new(now: f64) -> Self {
        Self { row: 1, col: 1, caps: false, symbols: false, opened: now }
    }
    /// Every key with its place: first row, column, rows high.
    pub fn keys(&self) -> impl Iterator<Item = (Key, usize, usize, usize)> + '_ {
        let rows = if self.symbols { SYMBOLS } else { LETTERS };
        let chars = rows.into_iter().enumerate().flat_map(move |(r, s)| {
            s.chars().enumerate().map(move |(c, ch)| (Key::Char(if self.caps { ch.to_ascii_uppercase() } else { ch }), r, c + 1, 1))
        });
        chars.chain(SIDES)
    }
    pub fn at(&self, row: usize, col: usize) -> Option<(Key, usize, usize, usize)> {
        self.keys().find(|k| k.2 == col && (k.1..k.1 + k.3).contains(&row))
    }
    /// Whether what this key switches is on.
    pub fn held(&self, k: Key) -> bool {
        k == Key::Caps && self.caps || k == Key::Symbols && self.symbols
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
            // Step over the whole key, and round the ends.
            Action::Up => o.row = o.at(row, col).map_or(0, |k| (k.1 + ROWS - 1) % ROWS),
            Action::Down => o.row = o.at(row, col).map_or(0, |k| (k.1 + k.3) % ROWS),
            Action::Left => o.col = (col + COLS - 1) % COLS,
            Action::Right => o.col = (col + 1) % COLS,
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
        for _ in 0..3 {
            s.input(Action::Left, 3.0); // over the keys at both sides, round to p
        }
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
            let o = Osk { symbols, ..Osk::new(0.0) };
            for r in 0..ROWS {
                for c in 0..COLS {
                    assert!(o.at(r, c).is_some(), "hole at {r},{c}");
                }
            }
        }
    }

    #[test]
    fn a_key_does_the_same_with_a_as_with_its_button() {
        let buttons = [("LS", Action::Caps), ("LT", Action::JumpBack), ("Y", Action::Search), ("X", Action::Details), ("Start", Action::Options)];
        let after = |s: &State| (s.entry.as_ref().map(|e| e.text.clone()), s.osk.as_ref().map(|o| (o.caps, o.symbols)), s.settings.gamertag.clone());
        let mut tried = 0;
        for (k, row, col, _) in Osk::new(0.0).keys() {
            let Some(name) = k.button() else { continue };
            let (mut with_a, mut with_button) = (typing("Me"), typing("Me"));
            let before = after(&with_a);
            with_a.osk_point(row, col);
            with_a.input(Action::Activate, 3.0);
            with_button.input(buttons.iter().find(|b| b.0 == name).unwrap().1, 3.0);
            assert_eq!(after(&with_a), after(&with_button), "{k:?}");
            assert_ne!(after(&with_a), before, "{k:?} does nothing");
            tried += 1;
        }
        assert_eq!(tried, buttons.len());
    }

    #[test]
    fn every_key_can_be_walked_to() {
        let (mut s, mut seen) = (typing(""), vec![]);
        for _ in 0..COLS {
            for _ in 0..ROWS {
                let o = s.osk.as_ref().unwrap();
                let k = o.at(o.row, o.col).unwrap().0;
                if !seen.contains(&k) {
                    seen.push(k);
                }
                s.input(Action::Down, 3.0);
            }
            s.input(Action::Right, 3.0);
        }
        assert_eq!(seen.len(), Osk::new(0.0).keys().count());
        // Through a high key and back is the same row again.
        s.osk_point(3, 1);
        s.input(Action::Left, 3.0);
        s.input(Action::Right, 3.0);
        assert_eq!(s.osk.as_ref().map(|o| (o.row, o.col)), Some((3, 1)));
    }

    #[test]
    fn b_leaves_the_name_as_it_was() {
        let mut s = typing("Me");
        s.type_char('x');
        s.input(Action::Back, 3.0);
        assert!(s.osk.is_none() && s.entry.is_none() && s.settings.gamertag.is_empty());
    }
}
