//! Turns the state at a moment in time into a flat list of quads and text.
//! Coordinates are in the 1280x720 design space.
use crate::{
    anim::Ease,
    brands::brand,
    guide::{Control, MUSIC, OPENING, PAGES, ROWS as GUIDE_ROWS},
    library::Game,
    osk::Osk,
    pad::Battery,
    picker::{Kind as Art, LIST, Stage},
    screens,
    shelf::Which,
    state::*,
};

pub type Rgba = [f32; 4];
pub const CONTENT_Y: f64 = 146.0;
const TAB_X: [(f64, f64); 8] =
    [(224., 78.), (339., 86.), (462., 82.), (581., 94.), (713., 88.), (838., 68.), (944., 128.), (1110., 90.)];
const PREVIEW_W: f64 = 104.0;
pub(crate) const HUGE: [f64; 4] = [-4000.0, -4000.0, 12000.0, 12000.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Fill,
    Image,
    Shadow,
    /// A piece of glass that bends and blurs whatever is behind it.
    Glass,
    /// Only the light on its rim.
    Rim,
    /// Like a fill, with an edge that is soft for as far as the first number of `dir`.
    Light,
}

/// `path` is a file, `icon:name` or `logo:name` for a built-in one, or `side:size:text` for text turned to read downwards. The size is in design units.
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
    /// How many of the first quads make up the background that glass shows.
    pub backdrop: usize,
    /// Pictures about to scroll into view.
    pub soon: Vec<ImageRef>,
}

/// Position, zoom, opacity and clipping shared by a group of items.
#[derive(Clone, Copy)]
pub(crate) struct Group {
    pub x: f64,
    pub y: f64,
    pub s: f64,
    pub a: f64,
    pub clip: [f64; 4],
}

impl Group {
    pub(crate) fn rect(&self, r: [f64; 4]) -> [f64; 4] {
        [self.x + r[0] * self.s, self.y + r[1] * self.s, r[2] * self.s, r[3] * self.s]
    }
    pub(crate) fn fade(&self, c: Rgba) -> Rgba {
        [c[0], c[1], c[2], c[3] * self.a as f32]
    }
    pub(crate) fn moved(&self, dx: f64, dy: f64) -> Self {
        Self { x: self.x + dx * self.s, y: self.y + dy * self.s, ..*self }
    }
    /// Scale around a point given in the group's own coordinates.
    pub(crate) fn zoomed(&self, s: f64, cx: f64, cy: f64) -> Self {
        Self { s: self.s * s, ..self.moved(cx * (1.0 - s), cy * (1.0 - s)) }
    }
}

impl Layer {
    fn push(&mut self, g: &Group, rect: [f64; 4], from: Rgba, to: Rgba, dir: [f32; 2], radius: f64, kind: Kind, image: Option<ImageRef>) {
        self.quads.push(Quad { rect: g.rect(rect), clip: g.clip, from: g.fade(from), to: g.fade(to), dir, radius: radius * g.s, kind, image });
    }
    pub(crate) fn fill(&mut self, g: &Group, r: [f64; 4], c: Rgba) {
        self.push(g, r, c, c, [0.0, 1.0], 0.0, Kind::Fill, None);
    }
    pub(crate) fn grad(&mut self, g: &Group, r: [f64; 4], a: Rgba, b: Rgba, dir: [f32; 2]) {
        self.push(g, r, a, b, dir, 0.0, Kind::Fill, None);
    }
    pub(crate) fn round(&mut self, g: &Group, r: [f64; 4], c: Rgba, radius: f64) {
        self.push(g, r, c, c, [0.0, 1.0], radius, Kind::Fill, None);
    }
    /// Glass tinted with a pair of colours, their opacity being how strong the tint is.
    pub(crate) fn glass(&mut self, g: &Group, rect: [f64; 4], a: Rgba, b: Rgba, radius: f64, lit: f64) {
        self.push_glass(g, rect, a, [b[0], b[1], b[2], lit as f32], radius, Kind::Glass);
    }
    pub(crate) fn rim(&mut self, g: &Group, rect: [f64; 4], radius: f64, lit: f64) {
        self.push_glass(g, rect, [0.0; 4], [0.0, 0.0, 0.0, lit as f32], radius, Kind::Rim);
    }
    fn push_glass(&mut self, g: &Group, rect: [f64; 4], from: Rgba, to: Rgba, radius: f64, kind: Kind) {
        self.quads.push(Quad { rect: g.rect(rect), clip: g.clip, from, to, dir: [g.s as f32, g.a as f32], radius: radius * g.s, kind, image: None });
    }
    pub(crate) fn tinted(&mut self, g: &Group, r: [f64; 4], path: String, c: Rgba) {
        let image = ImageRef { path, w: r[2].round() as u32, h: r[3].round() as u32 };
        self.push(g, r, c, c, [0.0, 1.0], 0.0, Kind::Image, Some(image));
    }
    /// A picture with rounded corners.
    pub(crate) fn photo(&mut self, g: &Group, r: [f64; 4], path: String, radius: f64) {
        self.image(g, r, path);
        self.quads.last_mut().unwrap().radius = radius * g.s;
    }
    pub(crate) fn image(&mut self, g: &Group, r: [f64; 4], path: String) {
        self.tinted(g, r, path, WHITE);
    }
    pub(crate) fn shadow(&mut self, g: &Group, r: [f64; 4], blur: f64, a: f32) {
        self.push(g, r, [0.0, 0.0, 0.0, a], [0.0, 0.0, 0.0, a], [0.0, 1.0], blur, Kind::Shadow, None);
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn text(&mut self, g: &Group, s: &str, size: f64, weight: u16, colour: Rgba, x: f64, y: f64, align: Align, width: f64, lines: usize) {
        if s.is_empty() || g.a <= 0.0 {
            return;
        }
        let [x, y, ..] = g.rect([x, y, 0.0, 0.0]);
        self.texts.push(Text { s: s.into(), size, weight, colour: g.fade(colour), x, y, align, width, lines, scale: g.s, clip: g.clip });
    }
}

pub const WHITE: Rgba = [1.0; 4];
pub(crate) const fn grey(v: f32, a: f32) -> Rgba {
    [v, v, v, a]
}
pub(crate) fn rgb(c: [u8; 3], delta: i32) -> Rgba {
    let f = |v: u8| (v as i32 + delta).clamp(0, 255) as f32 / 255.0;
    [f(c[0]), f(c[1]), f(c[2]), 1.0]
}

/// A stable pair of colours for games without artwork.
pub(crate) fn title_colours(title: &str) -> (Rgba, Rgba) {
    let h = title.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    const P: [[u8; 3]; 8] =
        [[38, 84, 124], [124, 45, 62], [46, 110, 84], [104, 74, 140], [150, 92, 38], [52, 96, 150], [92, 104, 44], [128, 58, 110]];
    let c = P[(h >> 8) as usize % P.len()];
    (rgb(c, 24), rgb(c, -34))
}

/// A tile's or cover's colours when it has no picture.
pub(crate) fn item_colours(s: &State, g: &Game, app: bool) -> (Rgba, Rgba) {
    let logo = g.icon.as_ref().and_then(|i| brand(i.to_str()?.strip_prefix("logo:")?));
    match logo {
        Some(b) => brand_colours(s, b.colour),
        // Icons come in every colour, so they get a quiet background.
        None if app => (rgb([66, 74, 82], 0), rgb([38, 43, 48], 0)),
        None => title_colours(&g.title),
    }
}

fn brand_colours(s: &State, c: [u8; 3]) -> (Rgba, Rgba) {
    let c = if s.settings.brand_colours { c } else { s.settings.accent };
    (rgb(c, 22), rgb(c, -26))
}

/// The tile style the user chose, applied to a pair of colours.
pub(crate) fn styled(s: &State, (a, b): (Rgba, Rgba)) -> (Rgba, Rgba) {
    match s.settings.tile_style {
        TileStyle::Gradient => (a, b),
        TileStyle::Flat => {
            let m = std::array::from_fn(|i| (a[i] + b[i]) / 2.0);
            (m, m)
        }
        TileStyle::Glass => ([a[0], a[1], a[2], 0.44], [b[0], b[1], b[2], 0.34]),
    }
}

/// The user's picture, or a person on the tile colour.
pub(crate) fn gamer(l: &mut Layer, s: &State, g: &Group, r: [f64; 4], picture: Option<String>) {
    l.grad(g, r, rgb(s.settings.accent, 28), rgb(s.settings.accent, -16), [1.0, 1.0]);
    let [x, y, k, _] = r;
    match picture {
        Some(p) => l.image(g, r, p),
        None => l.image(g, [x + k * 0.16, y + k * 0.16, k * 0.68, k * 0.68], "icon:person".into()),
    }
}

pub(crate) fn glassy(s: &State) -> bool {
    s.settings.tile_style == TileStyle::Glass
}

/// Pieces of glass stand a little apart, so that each has a rim of its own.
const APART: f64 = 3.0;
const ROUND: f64 = 20.0;

/// A tile without anything on it.
fn slab(l: &mut Layer, s: &State, g: &Group, r: [f64; 4], colours: (Rgba, Rgba), focus: f64) {
    let (a, b) = styled(s, colours);
    if glassy(s) { l.glass(g, r, a, b, ROUND, focus) } else { l.grad(g, r, a, b, [1.0, 1.0]) }
}

/// The background of a button or a row in a list, in the tile style the user chose.
pub(crate) fn panel(l: &mut Layer, s: &State, g: &Group, r: [f64; 4], on: bool, dark: f32) {
    let c = rgb(s.settings.accent, 0);
    if glassy(s) {
        let c = if on { [c[0], c[1], c[2], 0.62] } else { [0.0, 0.0, 0.0, dark * 0.62] };
        l.glass(g, r, c, c, (r[3] / 2.0).min(14.0), if on { 1.0 } else { 0.0 });
    } else {
        l.fill(g, r, if on { c } else { [0.0, 0.0, 0.0, dark] });
    }
}

/// Which part of a neighbouring tab shows at the screen edge.
fn crop(key: &str, previous: bool) -> f64 {
    match (previous, key) {
        (true, "settings") => 954.0,
        (true, "media" | "music" | "apps") => 938.0,
        (true, "games") => 913.0,
        (true, _) => 910.0,
        (false, "games") => 258.0,
        (false, "media" | "music" | "apps") => 236.0,
        (false, _) => 224.0,
    }
}

/// Finds a user picture for a tile or background, if there is one.
pub type Pictures<'a> = &'a dyn Fn(&str) -> Option<String>;

fn file(p: &std::path::Path) -> String {
    p.to_string_lossy().into_owned()
}

pub(crate) fn tile(l: &mut Layer, s: &State, pics: Pictures, t: &Tile, g: &Group, focus: f64) {
    if !s.shown(t) {
        return;
    }
    let glass = glassy(s);
    let [x, y, w, h] = t.rect;
    let r = if glass { [x + APART, y + APART, w - 2.0 * APART, h - 2.0 * APART] } else { t.rect };
    let [x, y, w, h] = r;
    let z = 1.0 + 0.07 * focus;
    let g = &g.zoomed(z, x + w / 2.0, y + h / 2.0);
    if glass {
        l.shadow(g, [x + 1.0, y + 5.0, w - 2.0, h], 14.0, 0.20 + 0.22 * focus as f32);
    } else if focus > 0.0 {
        l.shadow(g, [x + 6.0, y + 6.0, w, h], 18.0, 0.42 * focus as f32);
    }
    let accent = || (rgb(s.settings.accent, 28), rgb(s.settings.accent, -16));
    if let TileAction::Friend(n) = t.action {
        let f = &s.friends.online[n];
        slab(l, s, g, r, accent(), focus);
        let k = h - 24.0;
        l.fill(g, [x + 12.0, y + 12.0, k, k], [0.0, 0.0, 0.0, 0.25]);
        l.image(g, [x + 12.0, y + 12.0, k, k], f.avatar.as_ref().map_or("icon:person".into(), |p| file(p)));
        let (tx, tw) = (x + k + 26.0, w - k - 38.0);
        l.text(g, &f.name, 20.0, 600, WHITE, tx, y + 22.0, Align::Left, tw, 1);
        l.text(g, f.game.as_deref().unwrap_or(f.status), 16.0, 400, grey(1.0, 0.85), tx, y + 50.0, Align::Left, tw, 2);
        return;
    }

    let swap = s.swapped(t);
    let item = s.tile_item(t).map(|r| (r, s.item(r)));
    // Tiles that show whatever was opened lately, rather than something of their own.
    let recent = matches!(t.action, TileAction::Recent(_) | TileAction::RecentGame(_) | TileAction::RecentApp(_));
    let picture = pics(&t.id).or_else(|| {
        let (r, game) = item?;
        let art = if w > h * 1.2 { game.wide.as_ref().or(game.cover.as_ref()) } else { game.cover.as_ref().or(game.wide.as_ref()) };
        // Only pictures the user picked replace the logo of a website.
        art.filter(|_| recent || r.app).map(|p| file(p))
    });
    let icon = match (swap, item) {
        (Some(w), i) => i.and_then(|i| i.1.icon.as_ref()).or(w.icon.as_ref()).map_or("icon:grid".into(), |p| file(p)),
        (None, Some((r, i))) if recent => i.icon.as_ref().map_or(if r.app { "icon:grid" } else { "" }.into(), |p| file(p)),
        (None, None) if recent => if matches!(t.action, TileAction::RecentApp(_)) { "icon:grid" } else { "icon:pad" }.into(),
        _ => t.logo.as_ref().map(|n| format!("logo:{n}")).or(t.icon.as_ref().map(|n| format!("icon:{n}"))).unwrap_or_default(),
    };
    let job = s.tube.job.filter(|_| item.is_some_and(|i| i.1.target == YOUTUBE));
    let colours = match (&job, item, swap) {
        (Some(_), ..) => (grey(0.34, 1.0), grey(0.22, 1.0)),
        (_, Some((r, i)), _) if recent || swap.is_some() => item_colours(s, i, r.app),
        (_, None, Some(_)) => (rgb([66, 74, 82], 0), rgb([38, 43, 48], 0)),
        (_, None, None) if recent => (grey(0.36, 1.0), grey(0.24, 1.0)),
        _ => t.logo.as_deref().and_then(brand).map_or_else(accent, |b| brand_colours(s, b.colour)),
    };
    slab(l, s, g, r, colours, focus);
    let label = match (swap, item) {
        (Some(w), i) => i.map_or(w.label.as_str(), |i| i.1.title.as_str()),
        (None, Some((_, i))) if recent && t.label.is_empty() => i.title.as_str(),
        _ => &t.label,
    };
    if let Some(p) = picture.filter(|_| job.is_none()) {
        if glass {
            l.photo(g, r, p, ROUND);
            if !label.is_empty() {
                l.round(g, [x + 7.0, y + h - 37.0, w - 14.0, 30.0], [0.0, 0.0, 0.0, 0.58], 15.0);
                l.rim(g, [x + 7.0, y + h - 37.0, w - 14.0, 30.0], 15.0, 0.0);
                l.text(g, label, 17.0, 400, WHITE, x + 21.0, y + h - 34.0, Align::Left, w - 42.0, 1);
            }
            return l.rim(g, r, ROUND, focus);
        }
        l.image(g, r, p);
        if !label.is_empty() {
            l.fill(g, [x, y + h - 30.0, w, 30.0], [0.0, 0.0, 0.0, 0.79]);
            l.text(g, label, 17.0, 400, WHITE, x + 8.0, y + h - 27.0, Align::Left, w - 16.0, 1);
        }
        return;
    }
    if !icon.is_empty() {
        let k = (w.min(h) * if icon.starts_with("icon:") { 0.38 } else { 0.42 }).round().min(112.0);
        let faint = if job.is_some() { 0.35 } else { 1.0 };
        l.tinted(g, [x + (w - k) / 2.0, y + (h - k) / 2.0 - 10.0, k, k], icon, grey(1.0, faint));
    }
    if let Some(j) = &job {
        let bar = [x + 13.0, y + h - 14.0, w - 26.0, 5.0];
        l.fill(g, bar, [0.0, 0.0, 0.0, 0.45]);
        l.fill(g, [bar[0], bar[1], bar[2] * j.part(), bar[3]], WHITE);
        l.text(g, &j.text(), 15.0, 400, WHITE, x + 13.0, y + h - 38.0, Align::Left, w - 22.0, 1);
        return;
    }
    if t.action == TileAction::Youtube && swap.is_none() && s.tube.update().is_some_and(|v| v != s.settings.tube_skip) {
        l.round(g, [x + w - 70.0, y + 8.0, 62.0, 20.0], [0.0, 0.0, 0.0, 0.55], 10.0);
        l.text(g, "Update", 13.0, 600, WHITE, x + w - 70.0, y + 9.0, Align::Centre, 62.0, 1);
    }
    if let Some(v) = s.tile_value(&t.action) {
        l.text(g, v, 14.0, 600, grey(1.0, 0.85), x + 13.0, y + 9.0, Align::Right, w - 26.0, 1);
    }
    l.text(g, label, 18.0, 400, WHITE, x + 13.0, y + h - 35.0, Align::Left, w - 22.0, 1);
}

fn tab(l: &mut Layer, top: &mut Layer, s: &State, pics: Pictures, i: usize, g: &Group, now: f64) {
    for (n, t) in s.layout.tabs[i].tiles.iter().enumerate() {
        let f = ((s.scale(i, n, now) - 1.0) / 0.07).clamp(0.0, 1.0);
        // Raised tiles go on their own layer so they cover their neighbours' text.
        tile(if f > 0.0 { &mut *top } else { &mut *l }, s, pics, t, g, f);
    }
    // Where friends will be, say why there are none.
    let first = s.layout.tabs[i].tiles.iter().find(|t| matches!(t.action, TileAction::Friend(_)));
    if let Some([x, y, ..]) = first.filter(|t| !s.shown(t)).map(|t| t.rect) {
        use crate::friends::Stage as F;
        let (title, text) = match s.friends.stage {
            F::NoKey | F::Refused => ("See who is online", "Choose Friends to connect your Steam friends."),
            F::Busy => ("Asking Steam who is online", ""),
            F::Failed(why) => ("Friends", why),
            F::Ready => ("No one is online right now", "Friends show up here as soon as they are."),
        };
        l.text(g, title, 26.0, 300, WHITE, x + 24.0, y + 12.0, Align::Left, 620.0, 1);
        l.text(g, text, 17.0, 400, grey(1.0, 0.8), x + 24.0, y + 52.0, Align::Left, 620.0, 2);
    }
}

pub(crate) fn button(l: &mut Layer, g: &Group, x: f64, name: &str, colour: Rgba, label: &str) -> f64 {
    l.round(g, [x, 675.0, 18.0, 18.0], colour, 9.0);
    l.text(g, name, 12.0, 600, WHITE, x, 676.0, Align::Centre, 18.0, 1);
    l.text(g, label, 15.0, 400, WHITE, x + 24.0, 674.0, Align::Left, 200.0, 1);
    x + 24.0 + label.len() as f64 * 8.0 + 22.0
}

pub(crate) const A: Rgba = [0.42, 0.70, 0.27, 1.0];
pub(crate) const B: Rgba = [0.80, 0.20, 0.18, 1.0];
pub(crate) const X: Rgba = [0.20, 0.46, 0.84, 1.0];
pub(crate) const Y: Rgba = [0.88, 0.76, 0.24, 1.0];

const PICK_X: f64 = 81.0;
const PICK_Y: f64 = 184.0;
const PICK_H: f64 = 470.0;
const PICK_GAP: f64 = 16.0;
const PICK_ROW: f64 = 50.0;

fn picker(l: &mut Layer, top: &mut Layer, s: &State, g: &Group, now: f64) {
    let Some(p) = &s.picker else { return };
    let e = Ease::CubicOut.at((now - p.opened) / 0.2);
    let g = &Group { a: g.a * e, ..g.moved(40.0 * (1.0 - e), 0.0) };
    let heading = match p.kind {
        Art::Cover => "cover",
        Art::Wide => "tile picture",
        Art::Hero => "background",
    };
    l.text(g, heading, 44.0, 300, WHITE, PICK_X, 40.0, Align::Left, 420.0, 1);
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
    let x = button(l, g, x, "X", X, match p.kind {
        Art::Cover => "Tile pictures",
        Art::Wide => "Backgrounds",
        Art::Hero => "Covers",
    });
    let x = button(l, g, x, "Y", Y, "Search");
    button(l, g, x, "B", B, "Back");
    l.text(g, "Pictures from SteamGridDB", 15.0, 400, WHITE, 899.0, 674.0, Align::Right, 300.0, 1);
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
    screens::shelf(&mut l, &mut top, s, &s.a_shelf(Which::Games, 0.0), &g, 0.0);
    for (i, r) in s.rows_everywhere().iter().enumerate() {
        over.text(&g, &r.label, 20.0, 600, WHITE, 438.0, 211.0 + (i % 7) as f64 * GUIDE_ROW, Align::Left, 270.0, 1);
        over.text(&g, &r.value, 20.0, 400, WHITE, 745.0, 211.0, Align::Right, 160.0, 1);
        over.soon.push(ImageRef { path: r.icon.clone(), w: 22, h: 22 });
    }
    over.text(&g, "Guide 0123456789: APM%", 21.0, 600, WHITE, 790.0, 164.0, Align::Left, 400.0, 1);
    over.text(&g, "Guide", 23.0, 300, WHITE, 354.0, 163.0, Align::Left, 220.0, 1);
    for p in 0..PAGES {
        over.text(&g, s.guide_title(p), 23.0, 600, WHITE, 354.0, 163.0, Align::Left, 220.0, 1);
        over.soon.push(ImageRef { path: format!("side:20:{}", s.guide_title(p)), w: GUIDE_SIDE as u32, h: GUIDE_H as u32 });
    }
    for i in ["previous", "next", "pause", "resume", "minus", "plus", "mute", "sound"] {
        over.soon.push(ImageRef { path: format!("icon:{i}"), w: 20, h: 20 });
    }
    [l, top, over]
}

/// Three layers: dashboard, raised tiles, then messages on top.
pub fn build(s: &State, pics: Pictures, now: f64) -> [Layer; 3] {
    let mut out = [Layer::default(), Layer::default(), Layer::default()];
    let [base, top, over] = &mut out;
    let full = Group { x: 0.0, y: 0.0, s: 1.0, a: 1.0, clip: HUGE };

    // The background reaches past the 16:9 area to fill any window shape.
    let behind = s.backdrop(pics("background"));
    let [a, b, c] = behind.as_ref().err().copied().unwrap_or([[14, 16, 18]; 3]).map(|c| rgb(c, 0));
    let (left, wide) = (-2000.0, 5280.0);
    base.fill(&full, [left, -2000.0, wide, 2001.0], a);
    base.fill(&full, [left, 719.0, wide, 2000.0], c);
    base.grad(&full, [left, 0.0, wide, 303.0], a, b, [0.0, 1.0]);
    base.grad(&full, [left, 302.0, wide, 418.0], b, c, [0.0, 1.0]);
    if let Ok(p) = behind {
        base.image(&full, s.window, p);
        base.fill(&full, s.window, [0.0, 0.0, 0.0, s.settings.background_dim as f32 / 100.0]);
    } else if glassy(s) {
        lights(base, s, &full, b);
    }
    base.backdrop = base.quads.len();

    let e = s.entrance.at(now);
    let open = s.screens_anim.at(now);
    let root = Group { a: e, ..full.zoomed(0.965 + 0.035 * e, 640.0, 360.0).moved(0.0, 18.0 * (1.0 - e)) };

    if open < 1.0 {
        let g = Group { a: root.a * (1.0 - open), ..root };
        let g = &g;
        let (at, glow) = (s.view.at(now), s.bar_glow.at(now));
        for (i, t) in s.layout.tabs.iter().enumerate() {
            let (x, w) = TAB_X.get(i).copied().unwrap_or((1130.0, 100.0));
            let near = (1.0 - (i as f64 - at).abs()).max(0.0) as f32;
            let alpha = 0.42 + 0.53 * near;
            if i == s.tab && glow > 0.0 {
                let hold = Group { a: g.a * glow, ..*g };
                base.round(&hold, [x - 14.0, 109.0, w + 28.0, 40.0], [1.0, 1.0, 1.0, 0.16], 3.0);
                base.fill(&hold, [x - 14.0, 146.0, w + 28.0, 3.0], WHITE);
            }
            base.text(g, &t.title, 27.0, 300, grey(1.0, alpha), x - 40.0, 110.0, Align::Centre, w + 80.0, 1);
        }
        base.text(g, &s.gamertag(), 19.0, 400, grey(1.0, 0.94), 784.0, 48.0, Align::Right, 360.0, 1);
        gamer(base, s, g, [1153.0, 46.0, 31.0, 31.0], pics("gamer"));
        if s.settings.show_clock {
            base.text(g, &s.clock, 19.0, 400, grey(1.0, 0.8), 224.0, 48.0, Align::Left, 200.0, 1);
        }

        let content = g.moved(0.0, CONTENT_Y);
        // At most two tabs can be in view, whichever way the slide is going.
        for i in at.floor() as usize..=at.ceil() as usize {
            tab(base, top, s, pics, i, &content.moved((i as f64 - at) * 1280.0, 0.0), now);
        }
        let peek = s.view.progress(now);

        // Slivers of the tabs on either side. They fade in late so they never sit on a moving tab.
        // A wide screen has room for more of them.
        let more = -s.window[0];
        for (n, left) in [(s.tab.checked_sub(1), true), (Some(s.tab + 1).filter(|&n| n < s.layout.tabs.len()), false)] {
            let Some(n) = n else { continue };
            let edge = if left { 0.0 } else { 1280.0 - PREVIEW_W };
            let shift = PREVIEW_W * (1.0 - peek) * if left { -1.0 } else { 1.0 };
            let from = crop(&s.layout.tabs[n].key, left);
            let (from_x, to_x) = if left { (-more, PREVIEW_W) } else { (edge, 1280.0 + more) };
            let clip = content.rect([from_x, 0.0, to_x - from_x, 502.0]);
            let pg = Group { a: content.a * 0.36 * peek.powi(3), clip, ..content.moved(edge - from + shift, 0.0) };
            for t in &s.layout.tabs[n].tiles {
                let x = t.rect[0] + edge - from + shift;
                if x < to_x && x + t.rect[2] > from_x {
                    tile(base, s, pics, t, &pg, 0.0);
                }
            }
        }
        if s.osk.is_none() {
            let t = s.focused_tile();
            let mut x = button(base, g, 112.0, "A", A, "Select");
            if s.bar {
                // Nothing on the tab is selected.
            } else if s.tile_item(t).is_some() {
                x = button(base, g, x, "X", X, "Details");
            } else if s.can_swap(s.tab, t) {
                x = button(base, g, x, "X", X, "Change app");
            }
            x = button(base, g, x, "Y", Y, "My Games");
            if s.layout.tabs[s.tab].key != "home" {
                button(base, g, x, "B", B, "Home");
            }
        }
    }
    if open > 0.0
        && let Some(screen) = s.screens.last().or(s.leaving.as_ref())
    {
        let g = Group { a: root.a * open, ..root.moved(40.0 * (1.0 - open), 0.0) };
        if s.picker.is_some() { picker(base, top, s, &g, now) } else { screens::draw([&mut *base, &mut *top, &mut *over], s, screen, pics, &g, now) }
    }
    if s.entry.is_some() {
        screens::entry(over, s, now);
    }
    if let Some(o) = &s.osk {
        keyboard(over, s, o, now);
    }
    if s.question.is_some() {
        screens::question(over, s, now);
    }
    if s.guide.as_ref().is_some_and(|g| !g.over_game) {
        guide(over, s, pics("gamer"), now);
    }
    toast(over, s, now);
    if let Some(m) = &s.meter {
        over.fill(&full, [8.0, 8.0, 620.0, 26.0], [0.0, 0.0, 0.0, 0.75]);
        over.text(&full, m, 14.0, 400, WHITE, 16.0, 11.0, Align::Left, 604.0, 1);
    }
    out
}

/// Large soft lights over a plain background. Glass needs something to bend.
fn lights(l: &mut Layer, s: &State, g: &Group, c: Rgba) {
    let towards = |to: Rgba, k: f32, a: f32| [c[0] + (to[0] - c[0]) * k, c[1] + (to[1] - c[1]) * k, c[2] + (to[2] - c[2]) * k, a];
    let accent = rgb(s.settings.accent, 40);
    // Middle, radius, how soft the edge is, and the colour.
    for (x, y, r, soft, c) in [
        (190.0, 600.0, 330.0, 150.0, towards(accent, 0.85, 0.55)),
        (1150.0, 150.0, 300.0, 170.0, towards(accent, 0.55, 0.45)),
        (700.0, 330.0, 250.0, 60.0, towards(WHITE, 0.55, 0.16)),
        (430.0, 210.0, 130.0, 14.0, towards(WHITE, 0.8, 0.13)),
        (905.0, 520.0, 170.0, 18.0, towards(WHITE, 0.8, 0.13)),
        (1010.0, 300.0, 70.0, 8.0, towards(WHITE, 0.9, 0.14)),
        (300.0, 440.0, 58.0, 7.0, towards(WHITE, 0.9, 0.12)),
    ] {
        l.push(g, [x - r, y - r, 2.0 * r, 2.0 * r], c, c, [soft as f32, 1.0], r, Kind::Light, None);
    }
}

/// The Guide alone, for its own see-through window over a game.
pub fn build_overlay(s: &State, pics: Pictures, now: f64) -> [Layer; 3] {
    let mut out = [Layer::default(), Layer::default(), Layer::default()];
    guide(&mut out[0], s, pics("gamer"), now);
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
    l.text(g, if s.entry.is_some() { "Start saves" } else { "Start searches" }, 15.0, 400, WHITE, x, 674.0, Align::Left, 200.0, 1);
}

/// Every section is always in view: the open one is wide, the others are strips on their own side of it.
const GUIDE_X: f64 = 295.0;
const GUIDE_SIDE: f64 = 50.0;
const GUIDE_OPEN: f64 = 490.0;

/// Left edge and width of a section while another one, or it itself, is open.
fn guide_column(page: usize, open: usize) -> (f64, f64) {
    let x = GUIDE_X + page as f64 * GUIDE_SIDE;
    match page.cmp(&open) {
        std::cmp::Ordering::Less => (x, GUIDE_SIDE),
        std::cmp::Ordering::Equal => (x, GUIDE_OPEN),
        std::cmp::Ordering::Greater => (x + GUIDE_OPEN - GUIDE_SIDE, GUIDE_SIDE),
    }
}

/// Where a button of the player is.
fn control_rect(c: Control) -> [f64; 4] {
    let x = guide_column(MUSIC, MUSIC).0;
    let (x, y, k) = match c {
        Control::Previous => (x + 16.0, 366.0, 36.0),
        Control::Next => (x + 438.0, 366.0, 36.0),
        Control::Play => (x + 224.0, 400.0, 42.0),
        Control::Quieter => (x + 16.0, 466.0, 36.0),
        Control::Louder => (x + 372.0, 466.0, 36.0),
        Control::Mute => (x + 438.0, 466.0, 36.0),
    };
    [x, y, k, k]
}

const CONTROLS: [Control; 6] = [Control::Previous, Control::Next, Control::Play, Control::Quieter, Control::Louder, Control::Mute];

fn minutes(t: f64) -> String {
    let t = t.max(0.0) as u64;
    if t >= 3600 { format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60) } else { format!("{}:{:02}", t / 60, t % 60) }
}

fn player(l: &mut Layer, s: &State, g: &Group, at: Control, now: f64) {
    let (x, w) = guide_column(MUSIC, MUSIC);
    let (ink, soft) = (hex(0x333638), hex(0x6A7378));
    let p = &s.player;
    let art = [x + w / 2.0 - 52.0, GUIDE_Y + 10.0, 104.0, 104.0];
    l.shadow(g, [art[0] + 3.0, art[1] + 3.0, art[2], art[3]], 10.0, 0.35);
    l.grad(g, art, rgb(s.settings.accent, 28), rgb(s.settings.accent, -16), [1.0, 1.0]);
    match p.song.as_ref().and_then(|s| s.cover.as_ref()) {
        Some(c) => l.image(g, art, file(c)),
        None => l.image(g, [art[0] + 30.0, art[1] + 30.0, 44.0, 44.0], "icon:note".into()),
    }
    let (title, by) = match &p.song {
        Some(s) => (s.title.as_str(), [s.artist.as_str(), s.app.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("  |  ")),
        None => ("Nothing is playing", "Start some music, and it shows up here".into()),
    };
    l.text(g, title, 20.0, 600, ink, x + 20.0, GUIDE_Y + 118.0, Align::Centre, w - 40.0, 1);
    l.text(g, &by, 15.0, 400, soft, x + 20.0, GUIDE_Y + 143.0, Align::Centre, w - 40.0, 1);

    // How far the song is.
    let (t, len) = (p.position(now), p.song.as_ref().map_or(0.0, |s| s.length));
    let bar = [x + 112.0, 381.0, 266.0, 7.0];
    l.round(g, bar, hex(0xB3BEC4), 3.5);
    if len > 0.0 {
        l.round(g, [bar[0], bar[1], (bar[2] * t / len).max(7.0), bar[3]], rgb(s.settings.accent, 0), 3.5);
    }
    if p.song.is_some() {
        l.text(g, &minutes(t), 14.0, 600, soft, x + 58.0, 374.0, Align::Right, 46.0, 1);
        l.text(g, &if len > 0.0 { minutes(len) } else { "--:--".into() }, 14.0, 600, soft, x + 386.0, 374.0, Align::Left, 46.0, 1);
    }

    l.fill(g, [x + 16.0, 453.0, w - 32.0, 1.0], hex(0xC0C8CA));
    let (level, muted) = p.volume.unwrap_or((0.0, false));
    let bar = [x + 64.0, 480.0, 298.0, 7.0];
    l.round(g, bar, hex(0xB3BEC4), 3.5);
    if level > 0.0 {
        l.round(g, [bar[0], bar[1], (bar[2] * level as f64).max(7.0), bar[3]], if muted { hex(0x8A9499) } else { rgb(s.settings.accent, 0) }, 3.5);
    }
    if p.volume.is_some() {
        let text = if muted { "Muted".into() } else { format!("Volume {:.0}%", level * 100.0) };
        l.text(g, &text, 14.0, 600, soft, bar[0], 458.0, Align::Centre, bar[2], 1);
    }

    let playing = p.song.as_ref().is_some_and(|s| s.playing);
    for c in CONTROLS {
        let r = control_rect(c);
        let (on, held) = (c == at, c == Control::Mute && muted);
        let k = r[2];
        let back = match (on, held) {
            (true, _) => rgb(s.settings.accent, 0),
            (_, true) => hex(0x8A9499),
            _ => hex(0xCBD3D7),
        };
        l.round(g, r, back, k / 2.0);
        let icon = match c {
            Control::Previous => "previous",
            Control::Next => "next",
            Control::Play if playing => "pause",
            Control::Play => "resume",
            Control::Quieter => "minus",
            Control::Louder => "plus",
            Control::Mute => "mute",
        };
        let i = (k * 0.55).round();
        l.tinted(g, [r[0] + (k - i) / 2.0, r[1] + (k - i) / 2.0, i, i], format!("icon:{icon}"), if on || held { WHITE } else { ink });
    }
}

const GUIDE_Y: f64 = 204.0;
const GUIDE_H: f64 = 315.0;
const GUIDE_ROW: f64 = 42.0;

pub(crate) fn hex(c: u32) -> Rgba {
    rgb([(c >> 16) as u8, (c >> 8) as u8, c as u8], 0)
}

fn guide(l: &mut Layer, s: &State, picture: Option<String>, now: f64) {
    let Some(gd) = &s.guide else { return };
    let t = now - gd.opened;
    let gone = gd.closing.map_or(0.0, |c| now - c);
    // Everything is there from the first frame and opens out from the middle as one piece.
    let full = Group { x: 0.0, y: 0.0, s: 1.0, a: Ease::CubicOut.at(t / 0.110) * (1.0 - Ease::SineIn.at(gone / 0.165)), clip: HUGE };
    l.fill(&full, HUGE, [0.0, 0.0, 0.0, 0.90]);
    let g = &full.zoomed(0.72 + 0.28 * Ease::CubicOut.at(t / OPENING), 640.0, 360.0).moved(0.0, -10.0 * Ease::CubicIn.at(gone / 0.190));

    let light = hex(0xE8EAEB);
    l.text(g, "Guide", 23.0, 300, light, 305.0, 163.0, Align::Left, 70.0, 1);
    l.text(g, if gd.friends { "Friends" } else { s.guide_title(gd.page) }, 23.0, 600, light, 378.0, 163.0, Align::Left, 220.0, 1);
    gamer(l, s, g, [616.0, 146.0, 48.0, 48.0], picture);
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

    let x = gd.shift.at(now);
    let body = g.moved(x, 0.0);
    let body = &Group { a: g.a * (1.0 - 0.28 * Ease::SineIn.at(gone / 0.115)) * (1.0 - 0.08 * (x / 26.0).abs()), ..body };

    for p in 0..PAGES {
        let (x, w) = guide_column(p, gd.page);
        let r = [x, GUIDE_Y, w, GUIDE_H];
        // The nearest strip on each side stands out from those further away.
        let (back, ink) = match p as isize - gd.page as isize {
            0 => (0xE5EAEB, 0),
            -1 => (0xE8EEEE, 0x3C4144),
            1 => (0x47545D, 0xDDE2E4),
            _ => (0xBBC6CC, 0x4A555D),
        };
        l.fill(body, r, hex(back));
        if p != gd.page {
            l.fill(body, [x + w - 1.0, GUIDE_Y, 1.0, GUIDE_H], hex(0xA9B3B8));
            l.tinted(body, r, format!("side:20:{}", s.guide_title(p)), hex(ink));
        }
    }

    let (x, w) = guide_column(gd.page, gd.page);
    if gd.page == MUSIC {
        player(l, s, body, gd.control, now);
    }
    let all = s.guide_rows();
    for (i, r) in all.iter().enumerate().skip(gd.top).take(GUIDE_ROWS) {
        let y = GUIDE_Y + (i - gd.top) as f64 * GUIDE_ROW;
        let on = i == gd.row();
        if on {
            l.fill(body, [x, y, w, GUIDE_ROW], rgb(s.settings.accent, 0));
        }
        l.fill(body, [x, y + GUIDE_ROW - 1.0, w, 1.0], hex(0xC0C8CA));
        let ink = if on { WHITE } else { hex(0x333638) };
        let g = &body.moved(if on { gd.nudge.at(now) } else { 0.0 }, 0.0);
        let room = if r.value.is_empty() { 420.0 } else { 270.0 };
        l.text(g, &r.label, 20.0, 600, ink, x + 18.0, y + 7.0, Align::Left, room, 1);
        l.text(g, &r.value, 20.0, 400, ink, x + 285.0, y + 7.0, Align::Right, 160.0, 1);
        if r.icon.starts_with("icon:") {
            l.tinted(g, [x + 455.0, y + 10.0, 22.0, 22.0], r.icon.clone(), ink);
        } else {
            l.image(g, [x + 451.0, y + 6.0, 30.0, 30.0], r.icon.clone());
        }
    }
    if all.len() > GUIDE_ROWS {
        // How much of a long list is in view.
        let (h, n) = (GUIDE_ROW * GUIDE_ROWS as f64, all.len() as f64);
        l.fill(body, [x + w - 4.0, GUIDE_Y + h * gd.top as f64 / n, 3.0, h * GUIDE_ROWS as f64 / n], hex(0x7B878D));
    }
    let foot = &body.moved(0.0, 537.0 - 675.0);
    let x = button(l, foot, 305.0, "A", A, "Select");
    let back = if gd.friends { "Back" } else if gd.over_game && s.game_in_front { "Back to game" } else { "Close" };
    button(l, foot, x, "B", B, back);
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

/// What is under a point given in design coordinates.
pub fn hit(s: &State, x: f64, y: f64, now: f64) -> Option<Hit> {
    if let Some(g) = &s.guide {
        if !(GUIDE_Y..GUIDE_Y + GUIDE_H).contains(&y) {
            return None;
        }
        let p = (0..PAGES).find(|&p| {
            let (l, w) = guide_column(p, g.page);
            (l..l + w).contains(&x)
        })?;
        if p != g.page {
            return Some(Hit::GuidePage(p));
        }
        if p == MUSIC {
            let on = |c: &Control| {
                let [l, t, w, h] = control_rect(*c);
                x >= l && y >= t && x < l + w && y < t + h
            };
            return CONTROLS.into_iter().find(on).map(Hit::Control);
        }
        let row = ((y - GUIDE_Y) / GUIDE_ROW) as usize;
        return Some(row + g.top).filter(|&i| row < GUIDE_ROWS && i < s.guide_rows().len()).map(Hit::GuideRow);
    }
    if s.question.is_some() {
        return screens::question_hit(s, x, y);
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
    if let Some(screen) = s.screens.last() {
        return screens::hit(s, screen, x, y, now);
    }
    if !s.view.done(now) {
        return None;
    }
    if (108.0..150.0).contains(&y) {
        return TAB_X.iter().take(s.layout.tabs.len()).position(|t| x >= t.0 - 8.0 && x < t.0 + t.1 + 8.0).map(Hit::Tab);
    }
    let y = y - CONTENT_Y;
    s.layout.tabs[s.tab].tiles.iter().position(|t| x >= t.rect[0] && y >= t.rect[1] && x < t.rect[0] + t.rect[2] && y < t.rect[1] + t.rect[3] && s.shown(t)).map(Hit::Tile)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{shelf::STRIP_X, state::tests::games};

    fn state(n: usize) -> State {
        let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
        s.set_games(games(n));
        s
    }

    #[test]
    fn a_huge_library_costs_no_more_to_draw() {
        let quads = |n| {
            let mut s = state(n);
            s.input(Action::Search, 1.0);
            for i in 0..4 {
                s.input(Action::NextTab, 3.0 + i as f64);
            }
            build(&s, &|_| None, 20.0).iter().map(|l| l.quads.len()).sum::<usize>()
        };
        assert_eq!(quads(100), quads(5000));
    }

    #[test]
    fn every_guide_section_can_be_seen_and_clicked() {
        let mut s = state(10);
        s.guide_press(false, 1.0);
        assert_eq!(hit(&s, 380.0, 120.0, 2.0), None, "tabs behind it are out of reach");
        for open in 0..PAGES {
            s.guide_page(open, 2.0);
            for p in (0..PAGES).filter(|&p| p != open) {
                let (x, w) = guide_column(p, open);
                assert!(w >= 50.0 && x >= GUIDE_X && x + w <= GUIDE_X + GUIDE_OPEN + 4.0 * GUIDE_SIDE);
                assert_eq!(hit(&s, x + w / 2.0, 300.0, 3.0), Some(Hit::GuidePage(p)), "{p} while {open} is open");
            }
            let drawn = build(&s, &|_| None, 9.0);
            for p in (0..PAGES).filter(|&p| p != open) {
                let name = format!("side:20:{}", s.guide_title(p));
                assert!(drawn.iter().flat_map(|l| &l.quads).any(|q| q.image.as_ref().is_some_and(|i| i.path == name)), "{name} is named");
            }
        }
        s.guide_page(0, 4.0);
        assert_eq!(hit(&s, 500.0, 250.0, 5.0), Some(Hit::GuideRow(1)));
        s.guide_page(MUSIC, 5.0);
        for c in CONTROLS {
            let [x, y, w, h] = control_rect(c);
            assert_eq!(hit(&s, x + w / 2.0, y + h / 2.0, 6.0), Some(Hit::Control(c)));
        }
    }

    #[test]
    fn the_guide_opens_all_together_from_the_middle() {
        let mut s = state(10);
        s.guide_press(true, 10.0);
        for ms in [8, 40, 90, 150, 219, 400] {
            let drawn = build_overlay(&s, &|_| None, 10.0 + ms as f64 / 1000.0);
            let strips: Vec<&Quad> = drawn[0].quads.iter().filter(|q| q.image.as_ref().is_some_and(|i| i.path.starts_with("side:"))).collect();
            let row = drawn[0].texts.iter().find(|t| t.s == "Home" && t.size == 20.0).unwrap();
            assert_eq!(strips.len(), PAGES - 1, "all of it is there after {ms} ms");
            assert!(strips.iter().all(|q| q.from[3] == row.colour[3]), "and equally visible");
            let (l, r) = (strips[0].rect, strips[PAGES - 2].rect);
            assert!((l[0] + r[0] + r[2] - 1280.0).abs() < 0.01, "centred");
        }
        assert!(!s.guide_moving(10.3), "and done soon");
    }

    #[test]
    fn pointer_finds_tiles_tabs_and_games() {
        let mut s = state(10);
        assert_eq!(hit(&s, 380.0, 120.0, 1.0), Some(Hit::Tab(1)));
        assert_eq!(hit(&s, 230.0, 180.0, 1.0), Some(Hit::Tile(0)));
        assert_eq!(hit(&s, 100.0, 400.0, 1.0), None);
        s.input(Action::Search, 2.0);
        assert_eq!(hit(&s, STRIP_X + 200.0, 200.0, 3.0), Some(Hit::Cover(1)));
        assert_eq!(hit(&s, STRIP_X + 190.0, 200.0, 3.0), None);
        assert_eq!(hit(&s, STRIP_X + 400.0, 125.0, 3.0), Some(Hit::Drop(1)));
        s.click(Hit::Drop(1), 4.0);
        assert_eq!(hit(&s, STRIP_X + 400.0, 160.0, 5.0), Some(Hit::MenuRow(0)));
        s.click(Hit::MenuRow(0), 5.0);
        s.click(Hit::Cover(3), 6.0);
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::Open { target, .. } if target.ends_with("/3"))));
        s.input(Action::Details, 7.0);
        assert_eq!(hit(&s, 400.0, 330.0, 8.0), Some(Hit::Row(0)));
        assert_eq!(hit(&s, 400.0, 370.0, 8.0), Some(Hit::Row(1)));
    }
}
