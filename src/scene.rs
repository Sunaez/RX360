//! Turns the state at a moment in time into a flat list of quads and text.
//! Coordinates are in the 1280x720 design space.
use crate::{
    anim::Ease,
    library::Game,
    osk::Osk,
    pad::Battery,
    picker::{Kind as Art, LIST, Stage},
    state::*,
};

pub type Rgba = [f32; 4];
pub const CONTENT_Y: f64 = 146.0;
const TAB_X: [(f64, f64); 8] =
    [(180., 58.), (274., 78.), (388., 86.), (512., 82.), (634., 94.), (776., 88.), (896., 68.), (994., 128.)];
const PREVIEW_W: f64 = 104.0;
const HUGE: [f64; 4] = [-4000.0, -4000.0, 12000.0, 12000.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Fill,
    Image,
    Shadow,
}

/// `path` is a file, `icon:name` for a built-in icon, or `side:size:text` for text turned to read downwards. The size is in design units.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ImageRef {
    pub path: String,
    pub w: u32,
    pub h: u32,
}

#[derive(Clone, Debug)]
pub struct Quad {
    pub rect: [f64; 4],
    pub clip: [f64; 4],
    pub from: Rgba,
    pub to: Rgba,
    /// Gradient direction; (0,1) is top to bottom.
    pub dir: [f32; 2],
    /// Corner radius, or blur for shadows.
    pub radius: f64,
    pub kind: Kind,
    pub image: Option<ImageRef>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Left,
    Centre,
    Right,
}

#[derive(Clone, Debug)]
pub struct Text {
    pub s: String,
    pub size: f64,
    pub weight: u16,
    pub colour: Rgba,
    pub x: f64,
    pub y: f64,
    pub align: Align,
    pub width: f64,
    pub lines: usize,
    pub scale: f64,
    pub clip: [f64; 4],
}

#[derive(Default)]
pub struct Layer {
    pub quads: Vec<Quad>,
    pub texts: Vec<Text>,
    /// Pictures about to scroll into view.
    pub soon: Vec<ImageRef>,
}

/// Position, zoom, opacity and clipping shared by a group of items.
#[derive(Clone, Copy)]
struct Group {
    x: f64,
    y: f64,
    s: f64,
    a: f64,
    clip: [f64; 4],
}

impl Group {
    fn rect(&self, r: [f64; 4]) -> [f64; 4] {
        [self.x + r[0] * self.s, self.y + r[1] * self.s, r[2] * self.s, r[3] * self.s]
    }
    fn fade(&self, c: Rgba) -> Rgba {
        [c[0], c[1], c[2], c[3] * self.a as f32]
    }
    fn moved(&self, dx: f64, dy: f64) -> Self {
        Self { x: self.x + dx * self.s, y: self.y + dy * self.s, ..*self }
    }
    /// Scale around a point given in the group's own coordinates.
    fn zoomed(&self, s: f64, cx: f64, cy: f64) -> Self {
        Self { s: self.s * s, ..self.moved(cx * (1.0 - s), cy * (1.0 - s)) }
    }
}

impl Layer {
    fn push(&mut self, g: &Group, rect: [f64; 4], from: Rgba, to: Rgba, dir: [f32; 2], radius: f64, kind: Kind, image: Option<ImageRef>) {
        self.quads.push(Quad { rect: g.rect(rect), clip: g.clip, from: g.fade(from), to: g.fade(to), dir, radius: radius * g.s, kind, image });
    }
    fn fill(&mut self, g: &Group, r: [f64; 4], c: Rgba) {
        self.push(g, r, c, c, [0.0, 1.0], 0.0, Kind::Fill, None);
    }
    fn grad(&mut self, g: &Group, r: [f64; 4], a: Rgba, b: Rgba, dir: [f32; 2]) {
        self.push(g, r, a, b, dir, 0.0, Kind::Fill, None);
    }
    fn round(&mut self, g: &Group, r: [f64; 4], c: Rgba, radius: f64) {
        self.push(g, r, c, c, [0.0, 1.0], radius, Kind::Fill, None);
    }
    fn tinted(&mut self, g: &Group, r: [f64; 4], path: String, c: Rgba) {
        let image = ImageRef { path, w: r[2].round() as u32, h: r[3].round() as u32 };
        self.push(g, r, c, c, [0.0, 1.0], 0.0, Kind::Image, Some(image));
    }
    fn image(&mut self, g: &Group, r: [f64; 4], path: String) {
        self.tinted(g, r, path, WHITE);
    }
    fn shadow(&mut self, g: &Group, r: [f64; 4], blur: f64, a: f32) {
        self.push(g, r, [0.0, 0.0, 0.0, a], [0.0, 0.0, 0.0, a], [0.0, 1.0], blur, Kind::Shadow, None);
    }
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, g: &Group, s: &str, size: f64, weight: u16, colour: Rgba, x: f64, y: f64, align: Align, width: f64, lines: usize) {
        if s.is_empty() || g.a <= 0.0 {
            return;
        }
        let [x, y, ..] = g.rect([x, y, 0.0, 0.0]);
        self.texts.push(Text { s: s.into(), size, weight, colour: g.fade(colour), x, y, align, width, lines, scale: g.s, clip: g.clip });
    }
}

pub const WHITE: Rgba = [1.0; 4];
const fn grey(v: f32, a: f32) -> Rgba {
    [v, v, v, a]
}
fn rgb(c: [u8; 3], delta: i32) -> Rgba {
    let f = |v: u8| (v as i32 + delta).clamp(0, 255) as f32 / 255.0;
    [f(c[0]), f(c[1]), f(c[2]), 1.0]
}

/// A stable pair of colours for games without artwork.
fn title_colours(title: &str) -> (Rgba, Rgba) {
    let h = title.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    const P: [[u8; 3]; 8] =
        [[38, 84, 124], [124, 45, 62], [46, 110, 84], [104, 74, 140], [150, 92, 38], [52, 96, 150], [92, 104, 44], [128, 58, 110]];
    let c = P[(h >> 8) as usize % P.len()];
    (rgb(c, 24), rgb(c, -34))
}

/// Which part of a neighbouring tab shows at the screen edge.
fn crop(key: &str, previous: bool) -> f64 {
    match (previous, key) {
        (true, "settings") => 954.0,
        (true, "media" | "music" | "apps") => 938.0,
        (true, "games") => 913.0,
        (true, _) => 910.0,
        (false, "bing") => 198.0,
        (false, "games") => 258.0,
        (false, "media" | "music" | "apps") => 236.0,
        (false, _) => 224.0,
    }
}

/// Finds a user picture for a tile or background, if there is one.
pub type Pictures<'a> = &'a dyn Fn(&str) -> Option<String>;

fn tile(l: &mut Layer, s: &State, pics: Pictures, t: &Tile, g: &Group, focus: f64) {
    let r = t.rect;
    let [x, y, w, h] = r;
    let z = 1.0 + 0.07 * focus;
    let g = &g.zoomed(z, x + w / 2.0, y + h / 2.0);
    if focus > 0.0 {
        l.shadow(g, [x + 6.0, y + 6.0, w, h], 18.0, 0.42 * focus as f32);
    }
    if t.action == TileAction::Search {
        l.fill(g, r, [1.0, 1.0, 1.0, 0.79]);
        l.fill(g, [x + 2.0, y + 2.0, w - 4.0, h - 4.0], [0.08, 0.08, 0.08, 1.0]);
        l.text(g, "Search the web", 19.0, 300, grey(1.0, 0.75), x, y - 32.0, Align::Left, w, 1);
        l.text(g, "bing", 44.0, 300, grey(1.0, 0.95), x - 224.0, y + 16.0, Align::Right, 200.0, 1);
        // Keep the end of a long query in view.
        let shown: String = s.query.chars().skip(s.query.chars().count().saturating_sub(20)).collect();
        if shown.is_empty() {
            l.text(g, "Type to search", 34.0, 300, grey(1.0, 0.35), x + 28.0, y + 22.0, Align::Left, w - 120.0, 1);
        } else {
            l.text(g, &format!("{shown}|"), 34.0, 300, grey(1.0, 0.95), x + 28.0, y + 22.0, Align::Left, w - 120.0, 1);
        }
        l.image(g, [x + w - 78.0, y + 22.0, 48.0, 48.0], "icon:search".into());
        return;
    }
    let game = t.game.and_then(|n| s.recent_game(n));
    let picture = pics(&t.id).or_else(|| {
        let game = game?;
        let art = if w > h * 1.2 { game.wide.as_ref().or(game.cover.as_ref()) } else { game.cover.as_ref().or(game.wide.as_ref()) };
        Some(art?.to_string_lossy().into_owned())
    });
    let (a, b) = match (game, t.game) {
        (Some(g), _) => title_colours(&g.title),
        (None, Some(_)) => (grey(0.36, 1.0), grey(0.24, 1.0)),
        _ => (rgb(s.settings.accent, 28), rgb(s.settings.accent, -16)),
    };
    l.grad(g, r, a, b, [1.0, 1.0]);
    let label = if t.label.is_empty() { game.map_or("", |g| g.title.as_str()) } else { &t.label };
    if let Some(p) = picture {
        l.image(g, r, p);
        if !label.is_empty() {
            l.fill(g, [x, y + h - 30.0, w, 30.0], [0.0, 0.0, 0.0, 0.79]);
            l.text(g, label, 17.0, 400, WHITE, x + 8.0, y + h - 27.0, Align::Left, w - 16.0, 1);
        }
        return;
    }
    if let Some(icon) = &t.icon {
        let k = (w.min(h) * 0.38).round().min(84.0);
        l.image(g, [x + (w - k) / 2.0, y + (h - k) / 2.0 - 10.0, k, k], format!("icon:{icon}"));
    } else if t.game.is_some() && game.is_none() {
        l.image(g, [x + w / 2.0 - 22.0, y + h / 2.0 - 22.0, 44.0, 44.0], "icon:pad".into());
    }
    l.text(g, label, 18.0, 400, WHITE, x + 13.0, y + h - 35.0, Align::Left, w - 22.0, 1);
}

fn tab(l: &mut Layer, top: &mut Layer, s: &State, pics: Pictures, i: usize, g: &Group, now: f64) {
    for (n, t) in s.layout.tabs[i].tiles.iter().enumerate() {
        let f = ((s.scale(i, n, now) - 1.0) / 0.07).clamp(0.0, 1.0);
        // Raised tiles go on their own layer so they cover their neighbours' text.
        tile(if f > 0.0 { &mut *top } else { &mut *l }, s, pics, t, g, f);
    }
}

fn button(l: &mut Layer, g: &Group, x: f64, name: &str, colour: Rgba, label: &str) -> f64 {
    l.round(g, [x, 675.0, 18.0, 18.0], colour, 9.0);
    l.text(g, name, 12.0, 600, WHITE, x, 676.0, Align::Centre, 18.0, 1);
    l.text(g, label, 15.0, 400, WHITE, x + 24.0, 674.0, Align::Left, 200.0, 1);
    x + 24.0 + label.len() as f64 * 8.0 + 22.0
}

const A: Rgba = [0.42, 0.70, 0.27, 1.0];
const B: Rgba = [0.80, 0.20, 0.18, 1.0];
const X: Rgba = [0.20, 0.46, 0.84, 1.0];
const Y: Rgba = [0.88, 0.76, 0.24, 1.0];

fn my_games(l: &mut Layer, top: &mut Layer, s: &State, g: &Group, now: f64) {
    l.text(g, "my games", 44.0, 300, WHITE, STRIP_X, 52.0, Align::Left, 500.0, 1);
    if s.games.is_empty() {
        let msg = if s.scanning { "Looking for games" } else { "No games found. Install one in Steam, or add your own in games.json." };
        l.text(g, msg, 22.0, 300, WHITE, STRIP_X, 300.0, Align::Left, 1100.0, 1);
        button(l, g, 112.0, "B", B, "Back");
        return;
    }
    l.text(g, &format!("{} of {}", s.sel + 1, s.games.len()), 19.0, 300, WHITE, 1280.0 - STRIP_X - 300.0, 74.0, Align::Right, 300.0, 1);
    let step = COVER_W + COVER_GAP;
    let scroll = s.scroll.at(now);
    // Only covers on screen are drawn, however large the library is.
    let first = ((scroll - STRIP_X - 20.0) / step).floor().max(0.0) as usize;
    let last = (((scroll + 1280.0 - STRIP_X + 20.0) / step).ceil() as usize).min(s.games.len());
    for i in first..last {
        let f = s.cover_scales.get(&i).map_or(0.0, |t| ((t.at(now) - 1.0) / 0.07).clamp(0.0, 1.0));
        let l = if f > 0.0 { &mut *top } else { &mut *l };
        cover(l, g, &s.games[i], STRIP_X + i as f64 * step - scroll, 160.0, f);
    }
    for i in (first.saturating_sub(6)..first).chain(last..(last + 6).min(s.games.len())) {
        if let Some(p) = &s.games[i].cover {
            l.soon.push(ImageRef { path: p.to_string_lossy().into_owned(), w: 176, h: 238 });
        }
    }
    let x = button(l, g, 112.0, "A", A, "Play");
    let x = button(l, g, x, "X", X, if s.settings.recent_first { "Sort A to Z" } else { "Sort by recent" });
    let x = button(l, g, x, "Y", Y, "Artwork");
    button(l, g, x, "B", B, "Back");
}

const PICK_X: f64 = 81.0;
const PICK_Y: f64 = 184.0;
const PICK_H: f64 = 470.0;
const PICK_GAP: f64 = 16.0;
const PICK_ROW: f64 = 50.0;

fn picker(l: &mut Layer, top: &mut Layer, s: &State, g: &Group, now: f64) {
    let Some(p) = &s.picker else { return };
    let e = Ease::CubicOut.at((now - p.opened) / 0.2);
    let g = &Group { a: g.a * e, ..g.moved(40.0 * (1.0 - e), 0.0) };
    l.text(g, if p.kind == Art::Cover { "cover" } else { "tile picture" }, 44.0, 300, WHITE, PICK_X, 40.0, Align::Left, 420.0, 1);
    // The search box.
    l.round(g, [520.0, 48.0, 680.0, 48.0], [0.0, 0.0, 0.0, 0.55], 4.0);
    l.image(g, [532.0, 60.0, 24.0, 24.0], "icon:search".into());
    let caret = if s.typing() { "|" } else { "" };
    l.text(g, &format!("{}{caret}", p.query), 20.0, 400, WHITE, 568.0, 58.0, Align::Left, 620.0, 1);

    let line = |l: &mut Layer, n: usize, t: &str| l.text(g, t, 22.0, if n == 0 { 400 } else { 300 }, WHITE, PICK_X, 220.0 + n as f64 * 40.0, Align::Left, 1110.0, 1);
    let mut a = None;
    match &p.stage {
        Stage::NeedKey { refused } => {
            line(l, 0, if *refused { "SteamGridDB did not accept that key." } else { "SteamGridDB needs a key of your own. It is free." });
            line(l, 1, "1.  Press A to open its website, and sign in with Steam.");
            line(l, 2, "2.  Make a key there and copy it.");
            line(l, 3, "3.  Come back here and press X, or Ctrl+V.");
            let x = button(l, g, 112.0, "A", A, "Open website");
            let x = button(l, g, x, "X", X, "Paste key");
            button(l, g, x, "B", B, "Back");
            return;
        }
        Stage::Busy(m) | Stage::Failed(m) => line(l, 0, m),
        Stage::Matches(m) => {
            a = Some("Pictures");
            l.text(g, "Which game is it?", 19.0, 300, WHITE, PICK_X, 126.0, Align::Left, 1110.0, 1);
            let clip = Group { clip: g.rect([0.0, PICK_Y - 2.0, 1280.0, PICK_ROW * LIST as f64 + 4.0]), ..*g };
            let up = p.scroll.at(now);
            for (i, it) in m.iter().enumerate().skip(up as usize).take(LIST + 1) {
                let y = PICK_Y + (i as f64 - up) * PICK_ROW;
                if i == p.sel {
                    l.fill(&clip, [PICK_X, y, 1118.0, PICK_ROW - 4.0], rgb(s.settings.accent, 0));
                }
                l.text(&clip, &it.name, 21.0, 400, WHITE, PICK_X + 16.0, y + 9.0, Align::Left, 1080.0, 1);
            }
        }
        Stage::Pictures(m, v) => {
            a = Some("Use this");
            l.text(g, &m.name, 19.0, 300, WHITE, PICK_X, 126.0, Align::Left, 800.0, 1);
            l.text(g, &format!("{} of {}", p.sel + 1, v.len()), 19.0, 300, WHITE, 899.0, 126.0, Align::Right, 300.0, 1);
            let (cols, rows, w, h) = p.kind.grid();
            let up = p.scroll.at(now);
            // Room above for the frame around the choice.
            let clip = Group { clip: g.rect([0.0, PICK_Y - 8.0, 1280.0, PICK_H + 6.0]), ..*g };
            let first = (up / p.kind.row_height()) as usize * cols;
            for (i, pic) in v.iter().enumerate().skip(first).take((rows + 1) * cols) {
                let r = [PICK_X + (i % cols) as f64 * (w + PICK_GAP), PICK_Y + (i / cols) as f64 * p.kind.row_height() - up, w, h];
                let l = if i == p.sel {
                    top.shadow(&clip, [r[0] + 4.0, r[1] + 4.0, w, h], 16.0, 0.5);
                    top.fill(&clip, [r[0] - 6.0, r[1] - 6.0, w + 12.0, h + 12.0], WHITE);
                    top.fill(&clip, [r[0] - 3.0, r[1] - 3.0, w + 6.0, h + 6.0], rgb(s.settings.accent, 0));
                    &mut *top
                } else {
                    &mut *l
                };
                l.fill(&clip, r, hex(0x3A4043));
                if let Some(t) = &pic.thumb {
                    l.image(&clip, r, t.to_string_lossy().into_owned());
                }
            }
        }
    }
    if s.osk.is_some() {
        return;
    }
    let x = a.map_or(112.0, |t| button(l, g, 112.0, "A", A, t));
    let x = button(l, g, x, "X", X, if p.kind == Art::Cover { "Tile pictures" } else { "Covers" });
    let x = button(l, g, x, "Y", Y, "Search");
    button(l, g, x, "B", B, "Back");
    l.text(g, "Pictures from SteamGridDB", 15.0, 400, WHITE, 899.0, 674.0, Align::Right, 300.0, 1);
}

fn cover(l: &mut Layer, g: &Group, game: &Game, x: f64, y: f64, focus: f64) {
    let (w, h) = (COVER_W, 327.0);
    let g = &g.zoomed(1.0 + 0.07 * focus, x + w / 2.0, y + h / 2.0);
    if focus > 0.0 {
        l.shadow(g, [x + 6.0, y + 6.0, w, h], 18.0, 0.42 * focus as f32);
    }
    l.fill(g, [x, y, w, h], grey(0.957, 1.0));
    let art = [x + 6.0, y + 6.0, 176.0, 238.0];
    let (a, b) = title_colours(&game.title);
    l.grad(g, art, a, b, [1.0, 1.0]);
    match &game.cover {
        Some(p) => l.image(g, art, p.to_string_lossy().into_owned()),
        None => l.text(g, &game.title, 22.0, 300, WHITE, x + 18.0, y + 22.0, Align::Left, 152.0, 6),
    }
    l.text(g, &game.title, 16.0, 600, grey(0.33, 1.0), x + 12.0, y + 252.0, Align::Left, w - 24.0, 2);
    let kind = if game.target.starts_with("steam:") { "Steam" } else { "PC" };
    l.text(g, kind, 14.0, 400, grey(0.47, 1.0), x + 12.0, y + 300.0, Align::Left, w - 24.0, 1);
}

/// Everything a tab slide, My Games or the Guide could show next, for preparing ahead of time.
pub fn upcoming(s: &State, pics: Pictures) -> Vec<[Layer; 3]> {
    let g = Group { x: 0.0, y: CONTENT_Y, s: 1.0, a: 1.0, clip: HUGE };
    (0..s.layout.tabs.len())
        .map(|i| {
            let mut l = Layer::default();
            for t in &s.layout.tabs[i].tiles {
                tile(&mut l, s, pics, t, &g, 0.0);
            }
            [l, Layer::default(), Layer::default()]
        })
        .chain([next_screens(s)])
        .collect()
}

fn next_screens(s: &State) -> [Layer; 3] {
    let g = Group { x: 0.0, y: 0.0, s: 1.0, a: 1.0, clip: HUGE };
    let (mut l, mut top, mut over) = (Layer::default(), Layer::default(), Layer::default());
    my_games(&mut l, &mut top, s, &g, 0.0);
    for (i, r) in s.rows_everywhere().iter().enumerate() {
        over.text(&g, &r.label, 20.0, 600, WHITE, 438.0, 211.0 + (i % 7) as f64 * GUIDE_ROW, Align::Left, 300.0, 1);
        over.text(&g, &r.value, 20.0, 400, WHITE, 745.0, 211.0, Align::Right, 120.0, 1);
        over.soon.push(ImageRef { path: format!("icon:{}", r.icon), w: 22, h: 22 });
    }
    over.text(&g, "Guide 0123456789: APM", 21.0, 600, WHITE, 790.0, 164.0, Align::Left, 400.0, 1);
    over.text(&g, "Guide", 23.0, 300, WHITE, 354.0, 163.0, Align::Left, 220.0, 1);
    for p in 0..crate::guide::PAGES {
        for (i, (_, w)) in GUIDE_COLS.into_iter().enumerate().filter(|(i, _)| *i != 2) {
            // Page p shows in column i when the open page is p + 2 - i.
            if (p + 2).checked_sub(i).is_some_and(|n| n < crate::guide::PAGES) {
                over.soon.push(ImageRef { path: format!("side:20:{}", s.guide_title(p)), w: w as u32, h: GUIDE_H as u32 });
            }
        }
    }
    [l, top, over]
}

/// Three layers: dashboard, raised tiles, then messages on top.
pub fn build(s: &State, pics: Pictures, now: f64) -> [Layer; 3] {
    let mut out = [Layer::default(), Layer::default(), Layer::default()];
    let [base, top, over] = &mut out;
    let full = Group { x: 0.0, y: 0.0, s: 1.0, a: 1.0, clip: HUGE };

    // The background reaches past the 16:9 area to fill any window shape.
    let bg = [-2000.0, 0.0, 5280.0, 720.0];
    base.fill(&full, [-2000.0, -2000.0, 5280.0, 2001.0], rgb([60, 65, 67], 0));
    base.fill(&full, [-2000.0, 719.0, 5280.0, 2000.0], rgb([199, 201, 200], 0));
    base.grad(&full, [bg[0], 0.0, bg[2], 303.0], rgb([60, 65, 67], 0), rgb([102, 107, 109], 0), [0.0, 1.0]);
    base.grad(&full, [bg[0], 302.0, bg[2], 418.0], rgb([102, 107, 109], 0), rgb([199, 201, 200], 0), [0.0, 1.0]);
    if let Some(p) = pics("background") {
        base.image(&full, [0.0, 0.0, 1280.0, 720.0], p);
        base.fill(&full, [0.0, 0.0, 1280.0, 720.0], [0.0, 0.0, 0.0, 0.2]);
    }

    let e = s.entrance.at(now);
    let open = s.games_anim.at(now);
    let root = Group { a: e, ..full.zoomed(0.965 + 0.035 * e, 640.0, 360.0).moved(0.0, 18.0 * (1.0 - e)) };

    if open < 1.0 {
        let g = Group { a: root.a * (1.0 - open), ..root };
        let g = &g;
        for (i, t) in s.layout.tabs.iter().enumerate() {
            let (x, w) = TAB_X.get(i).copied().unwrap_or((1130.0, 100.0));
            let alpha = if i == s.tab { 0.95 } else { 0.42 };
            base.text(g, &t.title, 27.0, 300, grey(1.0, alpha), x - 40.0, 110.0, Align::Centre, w + 80.0, 1);
        }
        base.text(g, &s.gamertag(), 19.0, 400, grey(1.0, 0.94), 784.0, 48.0, Align::Right, 360.0, 1);
        base.grad(g, [1153.0, 46.0, 31.0, 31.0], rgb(s.settings.accent, 28), rgb(s.settings.accent, -16), [1.0, 1.0]);
        base.image(g, [1158.0, 51.0, 21.0, 21.0], "icon:person".into());

        let content = g.moved(0.0, CONTENT_Y);
        let mut peek = 1.0;
        if let Some(sl) = s.slide {
            let p = Ease::QuartInOut.at((now - sl.start) / SLIDE);
            peek = p;
            let d = if sl.to > sl.from { 1.0 } else { -1.0 };
            tab(base, top, s, pics, sl.from, &content.moved(-d * 1280.0 * p, 0.0), now);
            tab(base, top, s, pics, sl.to, &content.moved(d * 1280.0 * (1.0 - p), 0.0), now);
        } else {
            tab(base, top, s, pics, s.tab, &content, now);
        }

        // Slivers of the tabs on either side. They fade in late so they never sit on a moving tab.
        for (n, left) in [(s.tab.checked_sub(1), true), (Some(s.tab + 1).filter(|&n| n < s.layout.tabs.len()), false)] {
            let Some(n) = n else { continue };
            let edge = if left { 0.0 } else { 1280.0 - PREVIEW_W };
            let shift = PREVIEW_W * (1.0 - peek) * if left { -1.0 } else { 1.0 };
            let from = crop(&s.layout.tabs[n].key, left);
            let clip = content.rect([edge, 0.0, PREVIEW_W, 502.0]);
            let pg = Group { a: content.a * 0.36 * peek.powi(3), clip, ..content.moved(edge - from + shift, 0.0) };
            for t in &s.layout.tabs[n].tiles {
                let x = t.rect[0] + edge - from + shift;
                if x < edge + PREVIEW_W && x + t.rect[2] > edge {
                    tile(base, s, pics, t, &pg, 0.0);
                }
            }
        }
        if s.osk.is_none() {
            let x = button(base, g, 112.0, "A", A, "Select");
            let x = button(base, g, x, "X", X, "My Games");
            button(base, g, x, "Y", Y, "Search");
        }
    }
    if open > 0.0 {
        let g = Group { a: root.a * open, ..root.moved(40.0 * (1.0 - open), 0.0) };
        if s.picker.is_some() { picker(base, top, s, &g, now) } else { my_games(base, top, s, &g, now) }
    }
    if let Some(o) = &s.osk {
        keyboard(over, s, o, now);
    }
    if s.guide.as_ref().is_some_and(|g| !g.over_game) {
        guide(over, s, now);
    }
    toast(over, s, now);
    if let Some(m) = &s.meter {
        over.fill(&full, [8.0, 8.0, 620.0, 26.0], [0.0, 0.0, 0.0, 0.75]);
        over.text(&full, m, 14.0, 400, WHITE, 16.0, 11.0, Align::Left, 604.0, 1);
    }
    out
}

/// The Guide alone, for its own see-through window over a game.
pub fn build_overlay(s: &State, now: f64) -> [Layer; 3] {
    let mut out = [Layer::default(), Layer::default(), Layer::default()];
    guide(&mut out[0], s, now);
    toast(&mut out[2], s, now);
    out
}

const KEY: (f64, f64) = (65.0, 44.0);
const KEYS_X: f64 = 315.0;
const KEYS_Y: f64 = 400.0;

fn keyboard(l: &mut Layer, s: &State, o: &Osk, now: f64) {
    let e = Ease::CubicOut.at((now - o.opened) / 0.160);
    let g = &Group { x: 0.0, y: 24.0 * (1.0 - e), s: 1.0, a: e, clip: HUGE };
    let (w, h) = (KEY.0 * crate::osk::COLS as f64, KEY.1 * 5.0);
    l.shadow(g, [KEYS_X + 6.0, KEYS_Y + 6.0, w, h], 18.0, 0.42);
    l.fill(g, [KEYS_X, KEYS_Y, w, h], hex(0xE9EEEE));
    let on = o.at(o.row, o.col).map(|k| (k.1, k.2));
    for (k, r, c, wide) in o.keys() {
        let [x, y, w, h] = [KEYS_X + c as f64 * KEY.0, KEYS_Y + r as f64 * KEY.1, wide as f64 * KEY.0, KEY.1];
        let lit = on == Some((r, c));
        let held = matches!(k, crate::osk::Key::Caps if o.caps) || matches!(k, crate::osk::Key::Symbols if o.symbols);
        if lit || held {
            l.fill(g, [x, y, w, h], if lit { rgb(s.settings.accent, 0) } else { hex(0xBBC6CC) });
        }
        l.fill(g, [x + w - 1.0, y, 1.0, h], hex(0xBBC3C6));
        l.fill(g, [x, y + h - 1.0, w, 1.0], hex(0xBBC3C6));
        let size = if wide == 1 { 21.0 } else { 17.0 };
        l.text(g, &Osk::label(k), size, 600, if lit { WHITE } else { hex(0x34383A) }, x, y + (h - size * 1.33) / 2.0, Align::Centre, w, 1);
    }
    let mut x = 315.0;
    for (n, c, t) in [("A", A, "Type"), ("X", X, "Delete"), ("Y", Y, "Space"), ("B", B, "Close")] {
        x = button(l, g, x, n, c, t);
    }
    l.text(g, "Start searches", 15.0, 400, WHITE, x, 674.0, Align::Left, 200.0, 1);
}

/// Left edge and width of each column: two pages before, the current one, two pages after.
const GUIDE_COLS: [(f64, f64); 5] = [(314., 48.), (362., 58.), (420., 490.), (910., 53.), (963., 45.)];
const GUIDE_Y: f64 = 204.0;
const GUIDE_H: f64 = 315.0;
const GUIDE_ROW: f64 = 42.0;

fn hex(c: u32) -> Rgba {
    rgb([(c >> 16) as u8, (c >> 8) as u8, c as u8], 0)
}

fn guide(l: &mut Layer, s: &State, now: f64) {
    let Some(gd) = &s.guide else { return };
    let t = now - gd.opened;
    let gone = gd.closing.map_or(0.0, |c| now - c);
    let full = Group { x: 0.0, y: 0.0, s: 1.0, a: Ease::CubicOut.at(t / 0.070) * (1.0 - Ease::SineIn.at(gone / 0.165)), clip: HUGE };
    l.fill(&full, HUGE, [0.0, 0.0, 0.0, 0.90]);
    let g = &full.zoomed(0.84 + 0.16 * Ease::CubicOut.at(t / 0.210), 640.0, 360.0).moved(0.0, -10.0 * Ease::CubicIn.at(gone / 0.190));

    let light = hex(0xE8EAEB);
    l.text(g, "Guide", 23.0, 300, light, 354.0, 163.0, Align::Left, 220.0, 1);
    l.grad(g, [607.0, 146.0, 48.0, 48.0], rgb(s.settings.accent, 28), rgb(s.settings.accent, -16), [1.0, 1.0]);
    l.image(g, [614.0, 153.0, 34.0, 34.0], "icon:person".into());
    l.text(g, &s.clock, 21.0, 600, light, 790.0, 164.0, Align::Left, 180.0, 1);

    if let Some(Battery::Level(n)) = s.pads.iter().flatten().flatten().next() {
        // A small battery with up to three bars.
        l.fill(g, [950.0, 172.0, 28.0, 14.0], light);
        l.fill(g, [978.0, 176.0, 3.0, 6.0], light);
        l.fill(g, [952.0, 174.0, 24.0, 10.0], [0.05, 0.05, 0.05, 1.0]);
        for i in 0..*n {
            l.fill(g, [953.0 + i as f64 * 8.0, 175.0, 6.0, 8.0], light);
        }
    }

    // The parts arrive one after another: labels, rows, then the outer pages.
    let part = |at: f64, dur: f64| Ease::SineOut.at((t - at) / dur);
    let x = gd.shift.at(now);
    let body = g.moved(x, 0.0);
    let body = &Group { a: g.a * (1.0 - 0.28 * Ease::SineIn.at(gone / 0.115)) * (1.0 - 0.08 * (x / 26.0).abs()), ..body };
    let fade = |a: f64| Group { a: body.a * a, ..*body };
    let (side, labels, rows) = (fade(part(0.430, 0.145)), fade(part(0.250, 0.120)), fade(part(0.285, 0.145)));

    const BACK: [u32; 5] = [0xBBC6CC, 0xE8EEEE, 0xE5EAEB, 0x47545D, 0xBBC6CC];
    const INK: [u32; 5] = [0x4A555D, 0x3C4144, 0, 0xDDE2E4, 0x4A555D];
    for (i, (x, w)) in GUIDE_COLS.into_iter().enumerate() {
        let column = if i == 1 || i == 2 { body } else { &side };
        let r = [x, GUIDE_Y, w, GUIDE_H];
        l.fill(column, r, hex(BACK[i]));
        if i < 2 {
            l.fill(column, [x + w - 1.0, GUIDE_Y, 1.0, GUIDE_H], hex(0xA9B3B8));
        }
        if let Some(p) = (gd.page + i).checked_sub(2).filter(|&p| i != 2 && p < crate::guide::PAGES) {
            l.tinted(if i == 1 { &labels } else { &side }, r, format!("side:20:{}", s.guide_title(p)), hex(INK[i]));
        }
    }

    let (x, w) = GUIDE_COLS[2];
    for (i, r) in s.guide_rows().iter().enumerate() {
        let y = GUIDE_Y + i as f64 * GUIDE_ROW;
        let on = i == gd.sel[gd.page];
        if on {
            l.fill(&rows, [x, y, w, GUIDE_ROW], rgb(s.settings.accent, 0));
        }
        l.fill(&rows, [x, y + GUIDE_ROW - 1.0, w, 1.0], hex(0xC0C8CA));
        let ink = if on { WHITE } else { hex(0x333638) };
        let g = &rows.moved(if on { gd.nudge.at(now) } else { 0.0 }, 0.0);
        l.text(g, &r.label, 20.0, 600, ink, x + 18.0, y + 7.0, Align::Left, 300.0, 1);
        l.text(g, &r.value, 20.0, 400, ink, x + 325.0, y + 7.0, Align::Right, 120.0, 1);
        l.tinted(g, [x + 455.0, y + 10.0, 22.0, 22.0], format!("icon:{}", r.icon), ink);
    }
    let foot = &rows.moved(0.0, 537.0 - 675.0);
    let x = button(l, foot, 336.0, "A", A, "Select");
    button(l, foot, x, "B", B, if gd.over_game { "Back to game" } else { "Close" });
}

fn toast(over: &mut Layer, s: &State, now: f64) {
    let full = Group { x: 0.0, y: 0.0, s: 1.0, a: 1.0, clip: HUGE };
    if let Some((msg, t)) = &s.toast {
        let a = ((now - t) / FADE).min((t + TOAST - now) / FADE).clamp(0.0, 1.0);
        let g = &Group { a, ..full };
        over.shadow(g, [430.0, 592.0, 420.0, 46.0], 16.0, 0.4);
        over.round(g, [430.0, 590.0, 420.0, 46.0], [0.10, 0.11, 0.11, 0.96], 23.0);
        over.text(g, msg, 18.0, 400, WHITE, 446.0, 601.0, Align::Centre, 388.0, 1);
    }
}

/// What the pointer is over, in design coordinates.
#[derive(Debug, PartialEq)]
pub enum Hit {
    Tab(usize),
    Tile(usize),
    Game(usize),
    GuidePage(usize),
    GuideRow(usize),
    Key(usize, usize),
    Pick(usize),
}

pub fn hit(s: &State, x: f64, y: f64, now: f64) -> Option<Hit> {
    if let Some(g) = &s.guide {
        if !(GUIDE_Y..GUIDE_Y + GUIDE_H).contains(&y) {
            return None;
        }
        let col = GUIDE_COLS.iter().position(|c| (c.0..c.0 + c.1).contains(&x))?;
        if col == 2 {
            return Some(((y - GUIDE_Y) / GUIDE_ROW) as usize).filter(|&i| i < s.guide_rows().len()).map(Hit::GuideRow);
        }
        return (g.page + col).checked_sub(2).filter(|&p| p < crate::guide::PAGES).map(Hit::GuidePage);
    }
    if s.osk.is_some() {
        let (c, r) = ((x - KEYS_X) / KEY.0, (y - KEYS_Y) / KEY.1);
        return (c >= 0.0 && r >= 0.0 && c < crate::osk::COLS as f64 && r < 5.0).then_some(Hit::Key(r as usize, c as usize));
    }
    if let Some(p) = &s.picker {
        let (x, y, up) = (x - PICK_X, y - PICK_Y, p.scroll.at(now));
        if x < 0.0 || !(0.0..PICK_H).contains(&y) {
            return None;
        }
        let i = match p.stage {
            Stage::Matches(_) => (y / PICK_ROW < LIST as f64 && x < 1118.0).then_some((y / PICK_ROW + up) as usize)?,
            Stage::Pictures(..) => {
                let (cols, _, w, h) = p.kind.grid();
                let (c, r) = (x / (w + PICK_GAP), (y + up) / p.kind.row_height());
                let on = c < cols as f64 && c.fract() * (w + PICK_GAP) < w && r.fract() * p.kind.row_height() < h;
                on.then_some(r as usize * cols + c as usize)?
            }
            _ => return None,
        };
        return (i < p.len()).then_some(Hit::Pick(i));
    }
    if s.games_open {
        let i = (x - STRIP_X + s.scroll.at(now)) / (COVER_W + COVER_GAP);
        return ((160.0..487.0).contains(&y) && i >= 0.0 && i.fract() * (COVER_W + COVER_GAP) < COVER_W && (i as usize) < s.games.len())
            .then_some(Hit::Game(i as usize));
    }
    if s.slide.is_some() {
        return None;
    }
    if (108.0..150.0).contains(&y) {
        return TAB_X.iter().take(s.layout.tabs.len()).position(|t| x >= t.0 - 8.0 && x < t.0 + t.1 + 8.0).map(Hit::Tab);
    }
    let y = y - CONTENT_Y;
    s.layout.tabs[s.tab].tiles.iter().position(|t| x >= t.rect[0] && y >= t.rect[1] && x < t.rect[0] + t.rect[2] && y < t.rect[1] + t.rect[3]).map(Hit::Tile)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(n: usize) -> State {
        let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
        s.set_games(
            (0..n)
                .map(|i| Game { title: format!("G{i}"), target: "x".into(), args: String::new(), cover: None, wide: None, last_played: 0 })
                .collect(),
        );
        s
    }

    #[test]
    fn a_huge_library_costs_no_more_to_draw() {
        let quads = |n| {
            let mut s = state(n);
            s.input(Action::Up, 1.0);
            s.input(Action::Activate, 2.0);
            for i in 0..4 {
                s.input(Action::NextTab, 3.0 + i as f64);
            }
            build(&s, &|_| None, 20.0).iter().map(|l| l.quads.len()).sum::<usize>()
        };
        assert_eq!(quads(100), quads(5000));
    }

    #[test]
    fn the_guide_takes_the_pointer() {
        let mut s = state(10);
        s.guide_press(false, 1.0);
        assert_eq!(hit(&s, 300.0, 120.0, 2.0), None, "tabs behind it are out of reach");
        assert_eq!(hit(&s, 500.0, 250.0, 2.0), Some(Hit::GuideRow(1)));
        assert_eq!(hit(&s, 930.0, 250.0, 2.0), Some(Hit::GuidePage(3)));
        assert_eq!(hit(&s, 330.0, 250.0, 2.0), Some(Hit::GuidePage(0)));
        s.guide_page(0, 2.0);
        assert_eq!(hit(&s, 330.0, 250.0, 3.0), None);
    }

    #[test]
    fn pointer_finds_tiles_tabs_and_games() {
        let mut s = state(10);
        assert_eq!(hit(&s, 300.0, 120.0, 1.0), Some(Hit::Tab(1)));
        assert_eq!(hit(&s, 230.0, 180.0, 1.0), Some(Hit::Tile(0)));
        assert_eq!(hit(&s, 100.0, 400.0, 1.0), None);
        s.input(Action::Up, 1.0);
        s.input(Action::Activate, 2.0);
        assert_eq!(hit(&s, STRIP_X + 200.0, 200.0, 3.0), Some(Hit::Game(1)));
        assert_eq!(hit(&s, STRIP_X + 190.0, 200.0, 3.0), None);
    }
}
