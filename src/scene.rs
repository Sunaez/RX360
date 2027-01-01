//! Turns the state at a moment in time into a flat list of quads and text.
//! Coordinates are in the 1280x720 design space.
use crate::{
    achievements::Grade,
    anim::{self, Ease},
    brands::brand,
    guide::{CLOSING, Control, Guide, Inner, MUSIC, OPENING, PAGES, ROWS as GUIDE_ROWS},
    joining::COLUMNS,
    lang::tr,
    library::Game,
    looks::{self, Buttons, Corners, GuideColours, Names, Pattern, Selected},
    notice::About,
    osk::{self, Key, Osk},
    pad::{Battery, Pads},
    picker::{Kind as Art, LIST, Stage},
    screens,
    shelf::{STRIP_X, Which},
    state::*,
    t,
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
    /// Only the outer edge, as thick as the first number of `dir`.
    Ring,
    /// One of `Pattern`, by its number in `dir`, from one colour at the top to another at the bottom.
    Pattern,
    /// Light on a glossy surface, with the thickness of its rim in `dir`.
    Gloss,
    /// A ring in eight pieces. `dir` is how much it shines, and which piece has the first colour: 8 is all of them.
    Arcs,
    /// The same in four pieces. 8 is all of them here, too.
    Quarters,
    /// A ball of metal, from its colour in the light to that in the shade.
    Orb,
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

/// How everything is written.
#[derive(Clone, Copy)]
pub struct Style {
    /// Compared to the usual size.
    larger: f64,
    contrast: bool,
    buttons: Buttons,
}

impl Default for Style {
    fn default() -> Self {
        Self { larger: 1.0, contrast: false, buttons: Buttons::Xbox }
    }
}

fn style(s: &State) -> Style {
    let s = &s.settings;
    Style { larger: s.text_size.clamp(100, 130) as f64 / 100.0, contrast: s.high_contrast, buttons: s.buttons }
}

fn layers(s: &State) -> Layers {
    let style = style(s);
    std::array::from_fn(|_| Layer { style, ..Default::default() })
}

/// The gamer picture of whoever has the Guide.
fn guide_picture(s: &State, pics: Pictures) -> Option<String> {
    if s.behind.is_none() {
        return pics("gamer");
    }
    let p = s.people.list.iter().find(|p| Some(&*p.id) == s.here())?;
    Some(p.picture.as_ref()?.to_string_lossy().into_owned())
}

/// What is drawn over one another. Within a layer, letters are over everything that is not one. So what
/// covers letters has to be in a layer further up.
pub const LAYERS: usize = 5;
pub type Layers = [Layer; LAYERS];

#[derive(Default)]
pub struct Layer {
    pub style: Style,
    pub quads: Vec<Quad>,
    pub texts: Vec<Text>,
    /// How many of the first quads make up the background that glass shows.
    pub backdrop: usize,
    /// Pictures about to scroll into view.
    pub soon: Vec<ImageRef>,
    /// The keyboard is over it, with hints of its own in the same place.
    typing: bool,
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
    /// Only what is inside this rectangle, too.
    pub(crate) fn within(&self, r: [f64; 4]) -> Self {
        let ([x, y, w, h], [a, b, c, d]) = (self.rect(r), self.clip);
        let (l, t) = (x.max(a), y.max(b));
        Self { clip: [l, t, ((x + w).min(a + c) - l).max(0.0), ((y + h).min(b + d) - t).max(0.0)], ..*self }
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
    /// A soft glow around a point.
    pub(crate) fn push_light(&mut self, g: &Group, (x, y): (f64, f64), r: f64, c: Rgba) {
        self.push(g, [x - r, y - r, 2.0 * r, 2.0 * r], c, c, [(r * g.s) as f32, 1.0], r, Kind::Light, None);
    }
    pub(crate) fn shadow(&mut self, g: &Group, r: [f64; 4], blur: f64, a: f32) {
        self.push(g, r, [0.0, 0.0, 0.0, a], [0.0, 0.0, 0.0, a], [0.0, 1.0], blur, Kind::Shadow, None);
    }
    /// A frame just inside `r`.
    pub(crate) fn ring(&mut self, g: &Group, r: [f64; 4], c: Rgba, radius: f64, thick: f64) {
        self.push(g, r, c, c, [(thick * g.s) as f32, 1.0], radius, Kind::Ring, None);
    }
    /// The shine of a glossy surface, laid over what it is made of.
    pub(crate) fn gloss(&mut self, g: &Group, r: [f64; 4], radius: f64, strength: f32) {
        self.push(g, r, grey(1.0, strength), grey(1.0, strength), [g.s as f32, 1.0], radius, Kind::Gloss, None);
    }
    /// Shades that go from one corner to the other, with round corners.
    pub(crate) fn slab(&mut self, g: &Group, r: [f64; 4], a: Rgba, b: Rgba, radius: f64) {
        self.push(g, r, a, b, [1.0, 1.0], radius, Kind::Fill, None);
    }
    /// One of the launcher's own texts, in the language that is chosen.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn text(&mut self, g: &Group, s: &str, size: f64, weight: u16, colour: Rgba, x: f64, y: f64, align: Align, width: f64, lines: usize) {
        if !s.is_empty() && g.a > 0.0 {
            self.raw(g, &tr(s), size, weight, colour, x, y, align, width, lines);
        }
    }
    /// A name, or a text that is in the right language already.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn raw(&mut self, g: &Group, s: &str, size: f64, weight: u16, mut colour: Rgba, x: f64, y: f64, align: Align, width: f64, lines: usize) {
        // Light, regular and semibold are what `platform::fonts` reads on Windows.
        debug_assert!(matches!(weight, 300 | 400 | 600), "no font of weight {weight} for {s}");
        if s.is_empty() || g.a <= 0.0 {
            return;
        }
        let k = self.style.larger;
        // Larger letters stay in the middle of the line they are on, and fewer lines fit.
        let (y, lines) = (y - size * (k - 1.0) * 0.665, ((lines as f64 / k) as usize).max(1));
        let size = size * k;
        if self.style.contrast {
            let v = if colour[0] + colour[1] + colour[2] > 1.5 { 1.0 } else { 0.0 };
            colour = [v, v, v, if colour[3] >= 0.6 { 1.0 } else { 0.75 }];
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

/// The colour of tiles and of whatever is selected.
pub(crate) fn accent(s: &State) -> [u8; 3] {
    if s.settings.high_contrast { [0, 60, 158] } else { s.settings.accent }
}

/// The frame around what is selected when everything has to stand out.
const YELLOW: Rgba = [1.0, 0.85, 0.0, 1.0];

/// Whether shapes have the straight edges that thin lines along them need.
pub(crate) fn straight(s: &State) -> bool {
    !glassy(s) && s.settings.corners == Corners::Square && !s.settings.high_contrast
}

/// How round the corners of tiles are.
fn roundness(s: &State) -> f64 {
    if s.settings.high_contrast { 0.0 } else if glassy(s) { ROUND } else { s.settings.corners.radius() }
}

/// Whether what is selected grows, and whether it has a frame.
fn stands_out(s: &State) -> (f64, bool) {
    match s.settings.selected {
        Selected::Grow => (1.0, s.settings.high_contrast),
        Selected::Frame => (0.0, true),
        Selected::Both => (1.0, true),
    }
}

/// The frame around something that is selected.
pub(crate) fn frame(l: &mut Layer, s: &State, g: &Group, [x, y, w, h]: [f64; 4], radius: f64, focus: f64) {
    if focus > 0.0 && stands_out(s).1 {
        let (t, c) = if s.settings.high_contrast { (6.0, YELLOW) } else { (4.0, WHITE) };
        l.ring(&Group { a: g.a * focus, ..*g }, [x - t, y - t, w + 2.0 * t, h + 2.0 * t], c, if radius > 0.0 { radius + t } else { 0.0 }, t);
    }
}

/// How much something grows while it is selected.
pub(crate) fn grown(s: &State, focus: f64) -> f64 {
    1.0 + 0.07 * focus * stands_out(s).0
}

fn brand_colours(s: &State, c: [u8; 3]) -> (Rgba, Rgba) {
    let c = if s.settings.brand_colours { under_white(c) } else { accent(s) };
    (rgb(c, 22), rgb(c, -26))
}

/// How well white letters show on a colour. 4.5 is enough for small ones.
fn contrast_with_white(c: [u8; 3]) -> f64 {
    let f = |v: u8| {
        let v = v as f64 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    1.05 / (0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]) + 0.05)
}

/// The same colour, only as much darker as white letters on it need.
fn under_white(c: [u8; 3]) -> [u8; 3] {
    let darker = |k: u32| c.map(|v| (v as u32 * k / 100) as u8);
    (1..=100).rev().map(darker).find(|c| contrast_with_white(*c) >= 4.5).unwrap_or(c)
}

/// The tile style the user chose, applied to a pair of colours.
pub(crate) fn styled(s: &State, (a, b): (Rgba, Rgba)) -> (Rgba, Rgba) {
    let k = s.settings.opacity.clamp(30, 100) as f32 / 100.0;
    let (a, b) = solid(s, (a, b));
    ([a[0], a[1], a[2], a[3] * k], [b[0], b[1], b[2], b[3] * k])
}

fn solid(s: &State, (a, b): (Rgba, Rgba)) -> (Rgba, Rgba) {
    match s.settings.tile_style {
        TileStyle::Gradient => (a, b),
        TileStyle::Flat => {
            let m = std::array::from_fn(|i| (a[i] + b[i]) / 2.0);
            (m, m)
        }
        // The light at the bottom looks brighter against a darker colour.
        TileStyle::Gloss => (a, [b[0] * 0.80, b[1] * 0.80, b[2] * 0.80, b[3]]),
        TileStyle::Glass => ([a[0], a[1], a[2], 0.44], [b[0], b[1], b[2], 0.34]),
    }
}

/// The user's picture, or a person on the tile colour.
pub(crate) fn gamer(l: &mut Layer, s: &State, g: &Group, r: [f64; 4], picture: Option<String>) {
    l.grad(g, r, rgb(accent(s), 28), rgb(accent(s), -16), [1.0, 1.0]);
    let [x, y, k, _] = r;
    match picture {
        Some(p) => l.image(g, r, p),
        None => l.image(g, [x + k * 0.16, y + k * 0.16, k * 0.68, k * 0.68], "icon:person".into()),
    }
}

pub(crate) fn glassy(s: &State) -> bool {
    s.settings.tile_style == TileStyle::Glass && !s.settings.high_contrast
}

fn glossy(s: &State) -> bool {
    s.settings.tile_style == TileStyle::Gloss && !s.settings.high_contrast
}

/// Pieces of glass stand a little apart, so that each has a rim of its own.
const APART: f64 = 3.0;
const ROUND: f64 = 20.0;

/// A tile without anything on it.
fn slab(l: &mut Layer, s: &State, g: &Group, r: [f64; 4], colours: (Rgba, Rgba), focus: f64) {
    if s.settings.high_contrast {
        l.fill(g, r, [0.0, 0.0, 0.0, 1.0]);
        return l.ring(g, r, WHITE, 0.0, 2.0);
    }
    let (a, b) = styled(s, colours);
    if glassy(s) {
        return l.glass(g, r, a, b, ROUND, focus);
    }
    l.slab(g, r, a, b, roundness(s));
    if glossy(s) {
        l.gloss(g, r, roundness(s), 0.80 + 0.20 * focus as f32);
    }
}

/// The background of a button or a row in a list, in the tile style the user chose.
pub(crate) fn panel(l: &mut Layer, s: &State, g: &Group, r: [f64; 4], on: bool, dark: f32) {
    let c = rgb(accent(s), 0);
    if s.settings.high_contrast {
        l.fill(g, r, if on { c } else { [0.0, 0.0, 0.0, 1.0] });
        l.ring(g, r, if on { YELLOW } else { WHITE }, 0.0, if on { 4.0 } else { 1.5 });
    } else if glassy(s) {
        let c = if on { [c[0], c[1], c[2], 0.62] } else { [0.0, 0.0, 0.0, dark * 0.62] };
        l.glass(g, r, c, c, (r[3] / 2.0).min(14.0), if on { 1.0 } else { 0.0 });
    } else {
        let radius = (r[3] / 2.0).min(roundness(s) * 0.7);
        l.round(g, r, if on { c } else { [0.0, 0.0, 0.0, dark] }, radius);
        // Less than on a tile, as there is writing all over it.
        if glossy(s) && r[3] < 100.0 {
            l.gloss(g, r, radius, if on { 0.55 } else { 0.24 });
        }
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
    let apart = s.settings.gap.min(8) as f64 + if glassy(s) { APART } else { 0.0 };
    let [x, y, w, h] = t.rect;
    let r = [x + apart, y + apart, w - 2.0 * apart, h - 2.0 * apart];
    let [x, y, w, h] = r;
    let g = &g.zoomed(grown(s, focus), x + w / 2.0, y + h / 2.0);
    let target = match (s.swapped(t), s.tile_item(t), &t.action) {
        (Some(w), ..) => Some(w.target.as_str()),
        (_, Some(r), _) => Some(s.item(r).target.as_str()),
        (_, _, TileAction::Youtube) => Some(YOUTUBE),
        _ => None,
    };
    let open = target.is_some_and(|t| s.open_as(t).is_some());
    tile_face(l, s, pics, t, g, r, focus, open);
    if open {
        running(l, g, x + 9.0, y + 9.0, w - 18.0);
    }
    frame(l, s, g, r, roundness(s), focus);
}

/// How high the sign that says something is open is.
pub(crate) const RUNNING: f64 = 26.0;

/// Says that something is open. Where the word has no room, the light says it.
pub(crate) fn running(l: &mut Layer, g: &Group, x: f64, y: f64, room: f64) {
    let word = tr("Running");
    let w = 32.0 + word.chars().count() as f64 * 9.0 * l.style.larger;
    let w = if w > room { RUNNING } else { w };
    l.round(g, [x, y, w, RUNNING], [0.0, 0.0, 0.0, 0.72], RUNNING / 2.0);
    l.round(g, [x + 8.0, y + 8.0, 10.0, 10.0], [0.45, 0.86, 0.32, 1.0], 5.0);
    if w > RUNNING {
        l.raw(g, &word, 16.0, 600, WHITE, x + 23.0, y + 2.0, Align::Left, w - 24.0, 1);
    }
}

/// What is playing now, over the lower part of the tile of whoever plays it.
fn playing(l: &mut Layer, s: &State, g: &Group, r: [f64; 4], radius: f64, song: &crate::guide::Song, icon: String, badge: Option<Rgba>) {
    let [x, y, w, h] = r;
    let large = h > 300.0;
    let band = if large { 118.0 } else { 62.0 };
    let (tx, tw) = (x + 13.0 + radius / 3.0, w - 26.0 - radius / 1.5);
    l.round(&g.within([x, y + h - band, w, band]), [x, y + h - band - radius, w, band + radius], [0.0, 0.0, 0.0, if s.settings.high_contrast { 1.0 } else { 0.79 }], radius);
    let top = y + h - band;
    if large {
        let app = match song.app.as_str() {
            _ if !song.playing => tr("Paused").into_owned(),
            "" => tr("Playing now").into_owned(),
            app => t!("Playing in {}", app),
        };
        l.raw(g, &app, 16.0, 600, grey(1.0, 0.85), tx, top + 9.0, Align::Left, tw, 1);
        l.raw(g, &song.title, 26.0, 300, WHITE, tx, top + 32.0, Align::Left, tw, 1);
        l.raw(g, &song.artist, 18.0, 400, grey(1.0, 0.9), tx, top + 74.0, Align::Left, tw, 1);
    } else {
        l.raw(g, &song.title, 20.0, 400, WHITE, tx, top + 5.0, Align::Left, tw, 1);
        let by = if song.playing { &song.artist } else { &*tr("Paused") };
        l.raw(g, by, 16.0, 400, grey(1.0, 0.9), tx, top + 33.0, Align::Left, tw, 1);
    }
    // Whose tile it is, as the cover takes the place of its logo.
    if let Some(c) = badge {
        let k = if large { 44.0 } else { 32.0 };
        let (bx, by) = (x + w - k - 9.0, y + 9.0);
        l.round(g, [bx, by, k, k], c, k / 2.0);
        l.tinted(g, [bx + k * 0.22, by + k * 0.22, k * 0.56, k * 0.56], icon, WHITE);
    }
}

#[allow(clippy::too_many_arguments)]
fn tile_face(l: &mut Layer, s: &State, pics: Pictures, t: &Tile, g: &Group, r: [f64; 4], focus: f64, open: bool) {
    let [x, y, w, h] = r;
    let glass = glassy(s);
    let radius = roundness(s);
    if glass {
        l.shadow(g, [x + 1.0, y + 5.0, w - 2.0, h], 14.0, 0.20 + 0.22 * focus as f32);
    } else if focus > 0.0 && stands_out(s).0 > 0.0 {
        l.shadow(g, [x + 6.0, y + 6.0, w, h], 18.0, 0.42 * focus as f32);
    }
    let own = || (rgb(accent(s), 28), rgb(accent(s), -16));
    if let TileAction::Friend(n) = t.action {
        let f = &s.friends.online[n];
        slab(l, s, g, r, own(), focus);
        let k = h - 24.0;
        l.fill(g, [x + 12.0, y + 12.0, k, k], [0.0, 0.0, 0.0, 0.25]);
        l.image(g, [x + 12.0, y + 12.0, k, k], f.avatar.as_ref().map_or("icon:person".into(), |p| file(p)));
        let (tx, tw) = (x + k + 26.0, w - k - 38.0);
        l.raw(g, &f.name, 20.0, 600, WHITE, tx, y + 22.0, Align::Left, tw, 1);
        let doing = f.game.clone().unwrap_or_else(|| tr(f.status).into_owned());
        l.raw(g, &doing, 16.0, 400, grey(1.0, 0.85), tx, y + 50.0, Align::Left, tw, 2);
        return;
    }

    let swap = s.swapped(t);
    let item = s.tile_item(t).map(|r| (r, s.item(r)));
    // Tiles that show whatever was opened lately, rather than something of their own.
    let recent = matches!(t.action, TileAction::Recent(_) | TileAction::RecentGame(_) | TileAction::RecentApp(_));
    let (offer, song) = (s.offer(t), s.song_on(t));
    let picture = pics(&t.id).or_else(|| song.and_then(|s| s.cover.as_ref()).map(|p| file(p))).or_else(|| {
        let (r, game) = item?;
        let art = if w > h * 1.2 { game.wide.as_ref().or(game.cover.as_ref()) } else { game.cover.as_ref().or(game.wide.as_ref()) };
        // Only pictures the user picked replace the logo of a website.
        art.filter(|_| recent || r.app).map(|p| file(p))
    });
    let others = s.song_of_others(t).is_some();
    let icon = match (swap, item) {
        _ if others => "icon:note".into(),
        (Some(w), i) => i.and_then(|i| i.1.icon.as_ref()).or(w.icon.as_ref()).map_or("icon:grid".into(), |p| file(p)),
        // Before it is here it has a note, as its own sign comes with it.
        (None, Some((_, i))) if t.action == TileAction::Liner && i.icon.is_some() => i.icon.as_ref().map_or("".into(), |p| file(p)),
        (None, Some((r, i))) if recent => i.icon.as_ref().map_or(if r.app { "icon:grid" } else { "" }.into(), |p| file(p)),
        (None, None) if offer.is_some() => offer.as_ref().map(|o| format!("icon:{}", o.1)).unwrap_or_default(),
        (None, None) if recent => if matches!(t.action, TileAction::RecentApp(_)) { "icon:grid" } else { "icon:pad" }.into(),
        _ => t.logo.as_ref().map(|n| format!("logo:{n}")).or(t.icon.as_ref().map(|n| format!("icon:{n}"))).unwrap_or_default(),
    };
    let colours = match (item, swap) {
        _ if others => own(),
        (Some((r, i)), None) if t.action == TileAction::Liner => item_colours(s, i, r.app),
        (Some((r, i)), _) if recent || swap.is_some() => item_colours(s, i, r.app),
        (None, Some(_)) => (rgb([66, 74, 82], 0), rgb([38, 43, 48], 0)),
        (None, None) if recent => (grey(0.36, 1.0), grey(0.24, 1.0)),
        _ => t.logo.as_deref().and_then(brand).map_or_else(own, |b| brand_colours(s, b.colour)),
    };
    slab(l, s, g, r, colours, focus);
    if let Some(song) = song {
        let badge = picture.is_some().then_some(colours.1);
        match picture {
            Some(p) => l.photo(g, r, p, radius),
            None => {
                let k = (w.min(h) * 0.42).round().min(112.0);
                let middle = (h - if h > 300.0 { 118.0 } else { 62.0 }) / 2.0;
                l.tinted(g, [x + (w - k) / 2.0, y + middle - k / 2.0, k, k], icon.clone(), WHITE);
            }
        }
        playing(l, s, g, r, radius, song, icon, badge);
        if glass {
            l.rim(g, r, ROUND, focus);
        } else if s.settings.high_contrast {
            l.ring(g, r, WHITE, 0.0, 2.0);
        }
        return;
    }
    let coming = match t.action {
        TileAction::Liner if swap.is_none() => s.liner.stage.says(crate::liner::NAME).zip(s.liner.stage.part()),
        TileAction::Youtube if swap.is_none() => s.tube.stage.says("YouTube").zip(s.tube.stage.part()),
        _ => None,
    };
    let label = match (swap, item) {
        _ if let Some((says, _)) = &coming => says.clone().into(),
        (Some(w), i) => i.map_or(w.label.as_str(), |i| i.1.title.as_str()).into(),
        (None, Some((_, i))) if recent && t.label.is_empty() => i.title.as_str().into(),
        _ if t.label.is_empty() => offer.as_ref().map_or("".into(), |o| tr(o.0)),
        _ => tr(&t.label),
    };
    let label: &str = &label;
    // The name may only be there while the tile is selected, or not at all.
    let named = match s.settings.names {
        Names::Always => 1.0,
        Names::Selected => focus,
        Names::Never => 0.0,
    };
    let n = &Group { a: g.a * named, ..*g };
    if let Some(p) = picture {
        if glass {
            l.photo(g, r, p, ROUND);
            if !label.is_empty() && named > 0.0 {
                l.round(n, [x + 7.0, y + h - 41.0, w - 14.0, 34.0], [0.0, 0.0, 0.0, 0.58], 17.0);
                l.rim(n, [x + 7.0, y + h - 41.0, w - 14.0, 34.0], 17.0, 0.0);
                l.raw(n, label, 20.0, 400, WHITE, x + 21.0, y + h - 38.0, Align::Left, w - 42.0, 1);
            }
            return l.rim(g, r, ROUND, focus);
        }
        l.photo(g, r, p, radius);
        if glossy(s) {
            l.gloss(g, r, radius, 0.45);
        }
        if !label.is_empty() && named > 0.0 {
            let strip = [x, y + h - 34.0, w, 34.0];
            // The same round corners as the tile, but only at the bottom.
            l.round(&n.within(strip), [x, y + h - 34.0 - radius, w, 34.0 + radius], [0.0, 0.0, 0.0, if s.settings.high_contrast { 1.0 } else { 0.79 }], radius);
            l.raw(n, label, 20.0, 400, WHITE, x + 8.0 + radius / 3.0, y + h - 31.0, Align::Left, w - 16.0 - radius / 1.5, 1);
        }
        if s.settings.high_contrast {
            l.ring(g, r, WHITE, 0.0, 2.0);
        }
        return;
    }
    // A longer name goes on over two lines, and the icon makes room for it, and for what is above it.
    // Where larger letters have no room, they are as large as they can be.
    let (k, needs) = (l.style.larger, label.chars().map(wide).sum::<f64>() * 20.0);
    let long = label.contains(' ') && needs > w - 24.0;
    let size = if long { 20.0 / k } else { 20.0 * ((w - 24.0) / (needs * k)).clamp(1.0 / k, 1.0) };
    let name_top = y + h - if long { 62.0 } else { 37.0 };
    if !icon.is_empty() {
        let k = (w.min(h) * if icon.starts_with("icon:") { 0.38 } else { 0.42 }).round().min(112.0);
        let least = if open { y + 9.0 + RUNNING + 3.0 } else { y + 6.0 };
        let k = k.min(name_top - 1.0 - least);
        let iy = (y + (h - k) / 2.0 - 10.0).min(name_top - 1.0 - k).max(least);
        l.tinted(g, [x + (w - k) / 2.0, iy, k, k], icon, WHITE);
    }
    let sign = match t.action {
        TileAction::Youtube if swap.is_none() && coming.is_none() && s.tube.update().is_some_and(|v| v != s.settings.tube_skip) => Some("Update"),
        TileAction::Liner if swap.is_none() && item.is_none() && !s.scanning_apps && coming.is_none() => Some("Get"),
        _ => None,
    };
    if let Some(sign) = sign {
        l.round(g, [x + w - 87.0, y + 9.0, 78.0, 26.0], [0.0, 0.0, 0.0, 0.55], 13.0);
        l.text(g, sign, 16.0, 600, WHITE, x + w - 87.0, y + 11.0, Align::Centre, 78.0, 1);
    }
    if let Some((_, part)) = coming {
        let bar = [x + 13.0, y + h - 8.0, w - 26.0, 4.0];
        l.round(g, bar, [1.0, 1.0, 1.0, 0.3], 2.0);
        l.round(g, [bar[0], bar[1], (bar[2] * part).max(4.0), 4.0], WHITE, 2.0);
    }
    if let Some(v) = s.tile_value(&t.action) {
        l.text(g, v, 16.0, 600, grey(1.0, 0.85), x + 13.0, y + 8.0, Align::Right, w - 26.0, 1);
    }
    l.raw(n, label, size, 400, WHITE, x + 13.0, name_top + (20.0 - size) * 0.665, Align::Left, w - 22.0, if long { (2.0 * k).ceil() as usize } else { 1 });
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
            F::NotLinked if s.signed_out => ("See who is online", "Sign in to see your friends."),
            F::NotLinked => ("See who is online", "Choose Friends to link your Steam account."),
            F::NoKey | F::Refused => ("See who is online", "Choose Friends to connect your Steam friends."),
            F::Busy => ("Asking Steam who is online", ""),
            F::Failed(why) => ("Friends", why),
            F::Ready => ("No one is online right now", "Friends show up here as soon as they are."),
        };
        l.text(g, title, 26.0, 300, WHITE, x + 24.0, y + 12.0, Align::Left, 620.0, 1);
        l.text(g, text, 17.0, 400, grey(1.0, 0.8), x + 24.0, y + 52.0, Align::Left, 620.0, 2);
    }
}

/// About how wide a letter is, compared to the size of the text.
fn wide(c: char) -> f64 {
    match c {
        ' ' | 'i' | 'j' | 'l' | 'I' | '.' | ',' | '\'' => 0.27,
        'f' | 'r' | 't' => 0.38,
        'm' | 'w' | 'M' | 'W' => 0.90,
        c if c.is_uppercase() => 0.64,
        _ => 0.56,
    }
}

/// How much smaller the names of the sections have to be, so that none touches the next one.
fn names_fit(s: &State, larger: f64) -> f64 {
    let names = TAB_X.iter().zip(&s.layout.tabs).map(|(&(x, w), t)| (x + w / 2.0, tr(&t.title).chars().map(wide).sum::<f64>() * 27.0 * larger));
    let names: Vec<(f64, f64)> = names.collect();
    names.windows(2).map(|n| (n[1].0 - n[0].0 - 14.0) / ((n[0].1 + n[1].1) / 2.0)).fold(1.0, f64::min)
}

/// The left and right edge of the tiles in every tab, and of a page that fills the screen. Whatever else is on one
/// keeps to them.
pub(crate) const HUB: [f64; 2] = [224.0, 1058.0];
pub(crate) const PAGE: [f64; 2] = [STRIP_X, 1280.0 - STRIP_X];
/// The top of the hints. Televisions may cut off the 36 at the bottom.
const HINT_Y: f64 = 660.0;
const HINT: f64 = 22.0;
const HINT_TEXT: f64 = 18.0;
/// The order they are in everywhere, and the colour of each.
const HINTS: [(&str, Rgba); 7] =
    [("A", [0.27, 0.51, 0.13, 1.0]), ("B", [0.80, 0.20, 0.18, 1.0]), ("X", [0.20, 0.46, 0.84, 1.0]), ("Y", [0.88, 0.76, 0.24, 1.0]), ("LB RB", DULL), ("RT", DULL), ("Start", DULL)];
const DULL: Rgba = [0.35, 0.35, 0.35, 1.0];

/// How wide a button is, as it is drawn on the screen. Those on the shoulders are longer than high.
fn sign_width(name: &str, k: f64) -> f64 {
    if matches!(name, "LB" | "RB" | "LT" | "RT") { (k * 1.45).round() } else { k }
}

/// A button of the controller: its letter or sign, in its colour, by the names of the controller the user chose.
fn sign(l: &mut Layer, g: &Group, [x, y]: [f64; 2], k: f64, name: &str) {
    let (w, kind) = (sign_width(name, k), l.style.buttons);
    let round = if w > k { k * 0.3 } else { k / 2.0 };
    let colour = HINTS.iter().find(|h| h.0 == name).map_or(DULL, |h| h.1);
    let plate = |l: &mut Layer, c: Rgba| {
        l.round(g, [x, y, w, k], c, round);
        // So that a green button is still one on a green background.
        l.ring(g, [x, y, w, k], grey(1.0, 0.35), round, 1.0);
    };
    // What the button in the same place is called on other controllers.
    let icon = match (kind, name) {
        (Buttons::Playstation, "A") => Some(("cross", [0.55, 0.70, 0.95, 1.0], 0.78)),
        (Buttons::Playstation, "B") => Some(("circle", [0.96, 0.45, 0.45, 1.0], 0.78)),
        (Buttons::Playstation, "X") => Some(("square", [0.90, 0.58, 0.82, 1.0], 0.78)),
        (Buttons::Playstation, "Y") => Some(("triangle", [0.36, 0.83, 0.70, 1.0], 0.78)),
        (Buttons::Playstation, "Start") => Some(("lines", WHITE, 0.66)),
        (Buttons::Nintendo, "Start") => Some(("plus", WHITE, 0.72)),
        (_, "Start") => Some(("resume", WHITE, 0.62)),
        _ => None,
    };
    if let Some((icon, c, part)) = icon {
        plate(l, if name == "Start" { DULL } else { [0.10, 0.11, 0.13, 1.0] });
        let i = (k * part).round();
        return l.tinted(g, [x + (w - i) / 2.0, y + (k - i) / 2.0, i, i], format!("icon:{icon}"), c);
    }
    let (name, colour) = match (kind, name) {
        (Buttons::Playstation, "LB") => ("L1", DULL),
        (Buttons::Playstation, "RB") => ("R1", DULL),
        (Buttons::Playstation, "LT") => ("L2", DULL),
        (Buttons::Playstation, "RT") => ("R2", DULL),
        (Buttons::Playstation, "LS") => ("L3", DULL),
        (Buttons::Nintendo, "A") => ("B", DULL),
        (Buttons::Nintendo, "B") => ("A", DULL),
        (Buttons::Nintendo, "X") => ("Y", DULL),
        (Buttons::Nintendo, "Y") => ("X", DULL),
        (Buttons::Nintendo, "LB") => ("L", DULL),
        (Buttons::Nintendo, "RB") => ("R", DULL),
        (Buttons::Nintendo, "LT") => ("ZL", DULL),
        (Buttons::Nintendo, "RT") => ("ZR", DULL),
        (_, n) => (n, colour),
    };
    plate(l, colour);
    // The button stays as large as it is when the letters are made larger.
    let size = k * if name.len() > 1 { 0.52 } else { 0.68 };
    let [tx, ty, ..] = g.rect([x, y + k / 2.0 - size * 0.665, 0.0, 0.0]);
    l.texts.push(Text { s: name.into(), size, weight: 600, colour: g.fade(WHITE), x: tx, y: ty, align: Align::Centre, width: w, lines: 1, scale: g.s, clip: g.clip });
}

/// What the buttons do here, always in the same order, from the left edge of what they are about.
pub(crate) fn hints(l: &mut Layer, g: &Group, [left, right]: [f64; 2], list: &[(&str, &str)]) {
    if l.typing {
        return;
    }
    debug_assert!(list.iter().all(|x| HINTS.iter().any(|h| h.0 == x.0)), "one of these has no place: {list:?}");
    let list: Vec<_> = HINTS.iter().filter_map(|h| list.iter().find(|x| x.0 == h.0)).map(|(n, t)| (n.split(' ').collect::<Vec<_>>(), tr(t))).collect();
    let signs = |n: &[&str]| n.iter().map(|n| sign_width(n, HINT) + 4.0).sum::<f64>() + 4.0;
    let larger = l.style.larger;
    let words = |t: &str| t.chars().map(wide).sum::<f64>() * HINT_TEXT * larger + 2.0;
    const GAP: f64 = 24.0;
    let all = list.iter().map(|(n, t)| signs(n) + words(t) + GAP).sum::<f64>() - GAP;
    // Long words in a large size still have to fit.
    let k = ((right - left) / all).min(1.0);
    let g = &g.zoomed(k, left, HINT_Y + HINT / 2.0);
    let mut x = left;
    for (names, text) in &list {
        for n in names {
            sign(l, g, [x, HINT_Y], HINT, n);
            x += sign_width(n, HINT) + 4.0;
        }
        x += 4.0;
        let w = words(text);
        l.raw(g, text, HINT_TEXT, 400, WHITE, x, HINT_Y + HINT / 2.0 - HINT_TEXT * 0.665, Align::Left, w + 30.0, 1);
        x += w + GAP;
    }
}

const PICK_X: f64 = PAGE[0];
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
    l.round(g, [520.0, 48.0, PAGE[1] - 520.0, 48.0], [0.0, 0.0, 0.0, 0.55], 4.0);
    l.image(g, [532.0, 60.0, 24.0, 24.0], "icon:search".into());
    let caret = if s.typing() { "|" } else { "" };
    l.raw(g, &format!("{}{caret}", p.query), 20.0, 400, WHITE, 568.0, 58.0, Align::Left, 620.0, 1);

    let line = |l: &mut Layer, n: usize, t: &str| l.text(g, t, 22.0, if n == 0 { 400 } else { 300 }, WHITE, PICK_X, 220.0 + n as f64 * 40.0, Align::Left, 1110.0, 1);
    let mut a = None;
    match &p.stage {
        Stage::NeedKey { refused } => {
            line(l, 0, if *refused { "SteamGridDB did not accept that key." } else { "SteamGridDB needs a key of your own. It is free." });
            line(l, 1, "1.  Press A to open its website, and sign in with Steam.");
            line(l, 2, "2.  Make a key there and copy it.");
            line(l, 3, "3.  Come back here and press X, or Ctrl+V.");
            return hints(l, g, PAGE, &[("A", "Open website"), ("B", "Back"), ("X", "Paste key")]);
        }
        Stage::Busy(m) | Stage::Failed(m) => line(l, 0, m),
        Stage::Matches(m) => {
            a = Some("Pictures");
            l.text(g, "Which game is it?", 20.0, 300, WHITE, PICK_X, 126.0, Align::Left, 1110.0, 1);
            let clip = Group { clip: g.rect([0.0, PICK_Y - 2.0, 1280.0, PICK_ROW * LIST as f64 + 4.0]), ..*g };
            let up = p.scroll.at(now);
            for (i, it) in m.iter().enumerate().skip(up as usize).take(LIST + 1) {
                let y = PICK_Y + (i as f64 - up) * PICK_ROW;
                if i == p.sel {
                    l.fill(&clip, [PICK_X, y, PAGE[1] - PICK_X, PICK_ROW - 4.0], rgb(accent(s), 0));
                }
                l.raw(&clip, &it.name, 21.0, 400, WHITE, PICK_X + 16.0, y + 9.0, Align::Left, 1080.0, 1);
            }
        }
        Stage::Pictures(m, v) => {
            a = Some("Use this");
            l.raw(g, &m.name, 20.0, 300, WHITE, PICK_X, 126.0, Align::Left, 800.0, 1);
            l.raw(g, &t!("{} of {}", p.sel + 1, v.len()), 20.0, 300, WHITE, PAGE[1] - 300.0, 126.0, Align::Right, 300.0, 1);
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
                    top.fill(&clip, [r[0] - 3.0, r[1] - 3.0, w + 6.0, h + 6.0], rgb(accent(s), 0));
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
    let next = match p.kind {
        Art::Cover => "Tile pictures",
        Art::Wide => "Backgrounds",
        Art::Hero => "Covers",
    };
    let list = [a.map(|t| ("A", t)), Some(("B", "Back")), Some(("X", next)), Some(("Y", "Search"))];
    hints(l, g, [PAGE[0], PAGE[1] - 300.0], &list.into_iter().flatten().collect::<Vec<_>>());
    l.text(g, "Pictures from SteamGridDB", 16.0, 400, WHITE, PAGE[1] - 300.0, 660.0, Align::Right, 300.0, 1);
}

/// Everything a tab slide, My Games or the Guide could show next, for preparing ahead of time.
pub fn upcoming(s: &State, pics: Pictures) -> Vec<Layers> {
    let g = Group { x: 0.0, y: CONTENT_Y, s: 1.0, a: 1.0, clip: HUGE };
    (0..s.layout.tabs.len())
        .map(|i| {
            let mut out = layers(s);
            for t in &s.layout.tabs[i].tiles {
                tile(&mut out[0], s, pics, t, &g, 0.0);
            }
            out
        })
        .chain([next_screens(s), people(s, pics)])
        .collect()
}

/// Everyone's pictures, as they are on the cards when a game asks who is playing.
fn people(s: &State, pics: Pictures) -> Layers {
    let mut out = layers(s);
    let g = Group { x: 0.0, y: 0.0, s: 1.0, a: 1.0, clip: HUGE };
    for p in &s.people.list {
        let own = (p.id == s.people.current).then(|| pics("gamer")).flatten();
        gamer(&mut out[0], s, &g, [0.0, 0.0, JOIN.0, JOIN.0], own.or_else(|| p.picture.as_ref().map(|p| p.to_string_lossy().into_owned())));
    }
    out[0].image(&g, [0.0, 0.0, 24.0, 24.0], "logo:steam".into());
    out[0].image(&g, [0.0, 0.0, JOIN.0 * 0.42, JOIN.0 * 0.42], "icon:plus".into());
    out
}

fn next_screens(s: &State) -> Layers {
    let g = Group { x: 0.0, y: 0.0, s: 1.0, a: 1.0, clip: HUGE };
    let mut out = layers(s);
    let [l, top, _, over, _] = &mut out;
    screens::shelf(l, top, s, &s.a_shelf(Which::Games, 0.0), &g, 0.0);
    for (i, r) in s.rows_everywhere().iter().enumerate() {
        over.raw(&g, &r.label, 20.0, 600, WHITE, 438.0, 211.0 + (i % 7) as f64 * GUIDE_ROW, Align::Left, 270.0, 1);
        over.raw(&g, &r.value, 20.0, 400, WHITE, 745.0, 211.0, Align::Right, 160.0, 1);
        over.soon.push(ImageRef { path: r.icon.clone(), w: 22, h: 22 });
    }
    over.raw(&g, "Guide 0123456789: APM%", 21.0, 600, WHITE, 790.0, 164.0, Align::Left, 400.0, 1);
    over.text(&g, "Guide", 23.0, 300, WHITE, 354.0, 163.0, Align::Left, 110.0, 1);
    for p in 0..PAGES {
        over.text(&g, s.guide_title(p), 23.0, 600, WHITE, 378.0, 163.0, Align::Left, 222.0, 1);
        over.soon.push(ImageRef { path: side(s, p), w: GUIDE_SIDE as u32, h: GUIDE_H as u32 });
    }
    for i in ["previous", "next", "pause", "resume", "minus", "plus", "mute", "sound"] {
        over.soon.push(ImageRef { path: format!("icon:{i}"), w: 20, h: 20 });
    }
    out
}

/// The picture with the name of a section of the Guide on its side.
fn side(s: &State, page: usize) -> String {
    format!("side:{}:{}", s.settings.text_size as usize / 5, tr(s.guide_title(page)))
}

/// How opaque the names of the tabs are that are not open.
const TAB_FAINT: f32 = 0.7;

/// The dashboard, raised tiles, what asks for something, and then the Guide and messages on top.
pub fn build(s: &State, pics: Pictures, now: f64) -> Layers {
    // The Guide may be that of somebody else.
    let (me, s) = (s, s.behind.as_deref().unwrap_or(s));
    let mut out = layers(s);
    out[3].style = style(me);
    out[0].typing = s.osk.is_some();
    let [base, top, over, last, front] = &mut out;
    let full = Group { x: 0.0, y: 0.0, s: 1.0, a: 1.0, clip: HUGE };
    // Behind the launch screen nothing has to be drawn. The game needs the graphics card now.
    if s.live.starting.as_ref().is_some_and(|x| x.leaving.is_none() && now >= x.opened + crate::play::STARTING_IN) {
        screens::starting(base, s, pics, now);
        if me.guide.as_ref().is_some_and(|g| !g.over_game) {
            guide(last, me, pics, now);
        }
        toast(last, me, now);
        crate::interlude::draw(front, me, pics("gamer"), now);
        return out;
    }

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
    if s.settings.pattern != Pattern::None && !s.settings.high_contrast {
        let which = Pattern::ALL.iter().position(|p| *p == s.settings.pattern).unwrap_or(0) as f32;
        let (top, bottom) = s.settings.pattern.strength();
        base.push(&full, s.window, grey(1.0, top), grey(1.0, bottom), [which, 1.0], 0.0, Kind::Pattern, None);
    }
    // The tabs at the top and the buttons at the bottom are written on the background itself.
    if !s.settings.high_contrast {
        let (up, down) = match s.backdrop(pics("background")) {
            Err([a, b, c]) => (looks::between(a, b, 146.0 / 303.0), looks::between(b, c, (694.0 - 302.0) / 418.0)),
            // A picture may well be white at the bottom. At the top there is more to lose, so it only gets what most need.
            Ok(_) => {
                let dim = 1.0 - s.settings.background_dim as f32 / 100.0;
                ([(170.0 * dim) as u8; 3], [(255.0 * dim) as u8; 3])
            }
        };
        // Patterns are white, and cover a part of what is there.
        let (more, most) = if s.settings.pattern == Pattern::None { (0.0, 0.0) } else { s.settings.pattern.strength() };
        let light = |c, k| looks::between(c, [255; 3], k);
        let (up, down) = (looks::shade_under(light(up, more * 0.4), TAB_FAINT), looks::shade_under(light(down, most), 1.0));
        let dark = |k: f32| [0.0, 0.0, 0.0, k];
        if up > 0.0 {
            base.fill(&full, [left, -2000.0, wide, 2150.0], dark(up));
            base.grad(&full, [left, 150.0, wide, 60.0], dark(up), dark(0.0), [0.0, 1.0]);
        }
        if down > 0.0 {
            base.grad(&full, [left, 590.0, wide, 80.0], dark(0.0), dark(down), [0.0, 1.0]);
            base.fill(&full, [left, 670.0, wide, 2050.0], dark(down));
        }
    }
    base.backdrop = base.quads.len();

    let e = s.entrance.at(now);
    let open = s.screens_anim.at(now);
    let root = Group { a: e, ..full.zoomed(0.965 + 0.035 * e, 640.0, 360.0).moved(0.0, 18.0 * (1.0 - e)) };

    if open < 1.0 {
        let g = Group { a: root.a * (1.0 - open), ..root };
        let g = &g;
        let (at, glow) = (s.view.at(now), s.bar_glow.at(now));
        let size = 27.0 * names_fit(s, base.style.larger);
        for (i, t) in s.layout.tabs.iter().enumerate() {
            let (x, w) = TAB_X.get(i).copied().unwrap_or((1130.0, 100.0));
            let near = (1.0 - (i as f64 - at).abs()).max(0.0) as f32;
            let alpha = TAB_FAINT + (1.0 - TAB_FAINT) * near;
            if i == s.tab && glow > 0.0 {
                let hold = Group { a: g.a * glow, ..*g };
                base.round(&hold, [x - 14.0, 109.0, w + 28.0, 40.0], [1.0, 1.0, 1.0, 0.16], 3.0);
                base.fill(&hold, [x - 14.0, 146.0, w + 28.0, 3.0], WHITE);
            }
            base.text(g, &t.title, size, 300, grey(1.0, alpha), x - 40.0, 110.0, Align::Centre, w + 80.0, 1);
            if s.settings.high_contrast && i == s.tab {
                base.fill(g, [x - 14.0, 146.0, w + 28.0, 4.0], YELLOW);
            }
        }
        let name = if s.signed_out { tr("Signed out").into_owned() } else { s.gamertag() };
        base.raw(g, &name, 20.0, 400, grey(1.0, 0.94), HUB[1] - 400.0, 48.0, Align::Right, 360.0, 1);
        gamer(base, s, g, [HUB[1] - 31.0, 46.0, 31.0, 31.0], pics("gamer").filter(|_| !s.signed_out));
        let time = [if s.settings.show_clock { s.clock.as_str() } else { "" }, s.date.as_str()];
        base.raw(g, time.join("   ").trim(), 20.0, 400, grey(1.0, 0.8), HUB[0], 48.0, Align::Left, 430.0, 1);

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
            // On the left that is where the icons of the last column are whole.
            let from = if left { 910.0 } else { HUB[0] };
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
        {
            let t = s.focused_tile();
            let mut list = vec![("A", "Select"), ("Y", "My Games"), ("LB RB", "Switch section"), ("Start", "Settings")];
            if s.bar {
                // Nothing on the tab is selected.
            } else if s.tile_item(t).is_some() {
                list.push(("X", "Details"));
            } else if s.can_swap(s.tab, t) {
                list.push(("X", "Change app"));
            }
            if s.layout.tabs[s.tab].key != "home" {
                list.push(("B", "Home"));
            }
            hints(base, g, [HUB[0], PAGE[1]], &list);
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
    screens::starting(over, s, pics, now);
    if me.guide.as_ref().is_some_and(|g| !g.over_game) {
        guide(last, me, pics, now);
    }
    toast(last, me, now);
    crate::interlude::draw(front, me, pics("gamer"), now);
    if let Some(m) = &me.meter {
        last.fill(&full, [8.0, 8.0, 620.0, 26.0], [0.0, 0.0, 0.0, 0.75]);
        last.raw(&full, m, 16.0, 400, WHITE, 16.0, 10.0, Align::Left, 604.0, 1);
    }
    out
}

/// Large soft lights over a plain background. Glass needs something to bend.
fn lights(l: &mut Layer, s: &State, g: &Group, c: Rgba) {
    let towards = |to: Rgba, k: f32, a: f32| [c[0] + (to[0] - c[0]) * k, c[1] + (to[1] - c[1]) * k, c[2] + (to[2] - c[2]) * k, a];
    let accent = rgb(accent(s), 40);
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
pub fn build_overlay(s: &State, pics: Pictures, now: f64) -> Layers {
    let mut out = layers(s);
    guide(&mut out[0], s, pics, now);
    // The name of someone new who joins a game.
    if let Some(o) = s.osk.as_ref().filter(|_| s.join_typing()) {
        screens::entry(&mut out[2], s, now);
        keyboard(&mut out[2], s, o, now);
    }
    toast(&mut out[3], s, now);
    out
}

const KEY: (f64, f64) = (58.0, 54.0);
/// The keys at the sides are wider, and a little apart from the letters.
const SIDE_KEY: f64 = 168.0;
const SIDE_GAP: f64 = 6.0;
/// The left and right edge of the keyboard, and of the box above it.
pub(crate) const KEYS: [f64; 2] = [176.0, 1104.0];
const KEYS_Y: f64 = 400.0;

fn key_rect((_, row, col, high): (Key, usize, usize, usize)) -> [f64; 4] {
    let (x, w) = match col {
        0 => (KEYS[0], SIDE_KEY),
        c if c == osk::COLS - 1 => (KEYS[1] - SIDE_KEY, SIDE_KEY),
        c => (KEYS[0] + SIDE_KEY + SIDE_GAP + (c - 1) as f64 * KEY.0, KEY.0),
    };
    [x, KEYS_Y + row as f64 * KEY.1, w, high as f64 * KEY.1]
}

fn keyboard(l: &mut Layer, s: &State, o: &Osk, now: f64) {
    let e = Ease::CubicOut.at((now - o.opened) / 0.160);
    let g = &Group { x: 0.0, y: 24.0 * (1.0 - e), s: 1.0, a: e, clip: HUGE };
    l.shadow(g, [KEYS[0] + 6.0, KEYS_Y + 6.0, KEYS[1] - KEYS[0], KEY.1 * osk::ROWS as f64], 18.0, 0.42);
    let on = o.at(o.row, o.col).map(|k| k.0);
    for key in o.keys() {
        let (k, [x, y, w, h]) = (key.0, key_rect(key));
        let (button, lit, held) = (k.button(), on == Some(k), o.held(k));
        let back = if lit { rgb(accent(s), 0) } else if held { hex(0x566167) } else if button.is_some() { hex(0xCCD4D7) } else { hex(0xE9EEEE) };
        l.fill(g, [x, y, w, h], back);
        l.fill(g, [x + w - 1.0, y, 1.0, h], hex(0xB2BBBF));
        l.fill(g, [x, y + h - 1.0, w, 1.0], hex(0xB2BBBF));
        if held {
            // So that it can be seen while it is selected, too.
            l.fill(g, [x, y, 5.0, h], WHITE);
        }
        let ink = if lit || held { WHITE } else { hex(0x2C3032) };
        if let Some(name) = button {
            // They line up, whichever button it is.
            let d = 26.0;
            sign(l, g, [x + 14.0 + (sign_width("LT", d) - sign_width(name, d)) / 2.0, y + (h - d) / 2.0], d, name);
            l.text(g, &k.label(), 17.0, 600, ink, x + 62.0, y + (h - 17.0 * 1.33) / 2.0, Align::Left, w - 66.0, 1);
        } else {
            l.raw(g, &k.label(), 23.0, 600, ink, x, y + (h - 23.0 * 1.33) / 2.0, Align::Centre, w, 1);
        }
    }
    hints(l, g, KEYS, &[("A", "Type"), ("B", "Close")]);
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

/// The colours of the Guide.
struct Shades {
    page: Rgba,
    line: Rgba,
    ink: Rgba,
    soft: Rgba,
    /// The empty part of a bar, and a button.
    bar: Rgba,
    knob: Rgba,
    held: Rgba,
    /// The strips, and what is written on them: just before the open one, just after it, and the others.
    strips: [(Rgba, Rgba); 3],
    edge: Rgba,
}

fn shades(s: &State) -> Shades {
    let two = |a, b| (hex(a), hex(b));
    if s.settings.high_contrast {
        let (black, white) = (hex(0), WHITE);
        return Shades { page: black, line: grey(1.0, 0.6), ink: white, soft: white, bar: grey(0.45, 1.0), knob: grey(0.25, 1.0), held: grey(0.5, 1.0), strips: [(black, white); 3], edge: white };
    }
    let dark = match s.settings.guide_colours {
        GuideColours::System => s.dark,
        GuideColours::Light => false,
        GuideColours::Dark => true,
    };
    if dark {
        return Shades {
            page: hex(0x1E2326),
            line: hex(0x353C40),
            ink: hex(0xE9EDEE),
            soft: hex(0xA3AEB3),
            bar: hex(0x495257),
            knob: hex(0x3A4247),
            held: hex(0x6A757B),
            strips: [two(0x2C3337, 0xDDE2E4), two(0x0F1214, 0xDDE2E4), two(0x23292C, 0xA3AEB3)],
            edge: hex(0x3A4247),
        };
    }
    Shades {
        page: hex(0xE5EAEB),
        line: hex(0xC0C8CA),
        ink: hex(0x333638),
        soft: hex(0x596166),
        bar: hex(0xB3BEC4),
        knob: hex(0xCBD3D7),
        held: hex(0x8A9499),
        strips: [two(0xE8EEEE, 0x3C4144), two(0x47545D, 0xDDE2E4), two(0xBBC6CC, 0x444E55)],
        edge: hex(0xA9B3B8),
    }
}

/// A few rows of the Guide, to show what it looks like.
pub(crate) fn sample(l: &mut Layer, s: &State, g: &Group, [x, y, w, _]: [f64; 4]) {
    let c = shades(s);
    let names = ["Home", "My Pins", "My Games", "My Apps", "Friends", "Settings"];
    const ROW: f64 = 42.0;
    l.shadow(g, [x + 6.0, y + 6.0, w, names.len() as f64 * ROW], 18.0, 0.4);
    for (i, n) in names.iter().enumerate() {
        let (y, on) = (y + i as f64 * ROW, i == 1);
        l.fill(g, [x, y, w, ROW], if on { rgb(accent(s), 0) } else { c.page });
        l.fill(g, [x, y + ROW - 1.0, w, 1.0], c.line);
        l.text(g, n, 20.0, 600, if on { WHITE } else { c.ink }, x + 18.0, y + 7.0, Align::Left, w - 36.0, 1);
    }
}

fn player(l: &mut Layer, s: &State, g: &Group, at: Control, now: f64) {
    let (x, w) = guide_column(MUSIC, MUSIC);
    let c = shades(s);
    let (ink, soft) = (c.ink, c.soft);
    let p = &s.player;
    let art = [x + w / 2.0 - 52.0, GUIDE_Y + 10.0, 104.0, 104.0];
    l.shadow(g, [art[0] + 3.0, art[1] + 3.0, art[2], art[3]], 10.0, 0.35);
    l.grad(g, art, rgb(accent(s), 28), rgb(accent(s), -16), [1.0, 1.0]);
    match p.song.as_ref().and_then(|s| s.cover.as_ref()) {
        Some(c) => l.image(g, art, file(c)),
        None => l.image(g, [art[0] + 30.0, art[1] + 30.0, 44.0, 44.0], "icon:note".into()),
    }
    let nothing = tr("Nothing is playing");
    let (title, by) = match &p.song {
        Some(s) => (s.title.as_str(), [s.artist.as_str(), s.app.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("  |  ")),
        None => (&*nothing, tr("Start some music, and it shows up here").into_owned()),
    };
    l.raw(g, title, 20.0, 600, ink, x + 20.0, GUIDE_Y + 118.0, Align::Centre, w - 40.0, 1);
    l.raw(g, &by, 16.0, 400, soft, x + 20.0, GUIDE_Y + 142.0, Align::Centre, w - 40.0, 1);

    // How far the song is.
    let (t, len) = (p.position(now), p.song.as_ref().map_or(0.0, |s| s.length));
    let bar = [x + 112.0, 381.0, 266.0, 7.0];
    l.round(g, bar, c.bar, 3.5);
    if len > 0.0 {
        l.round(g, [bar[0], bar[1], (bar[2] * t / len).max(7.0), bar[3]], rgb(accent(s), 0), 3.5);
    }
    if p.song.is_some() {
        l.raw(g, &minutes(t), 16.0, 600, soft, x + 42.0, 373.0, Align::Right, 62.0, 1);
        l.raw(g, &if len > 0.0 { minutes(len) } else { "--:--".into() }, 16.0, 600, soft, x + 386.0, 373.0, Align::Left, 62.0, 1);
    }

    l.fill(g, [x + 16.0, 453.0, w - 32.0, 1.0], c.line);
    let (level, muted) = p.volume.unwrap_or((0.0, false));
    let bar = [x + 64.0, 480.0, 298.0, 7.0];
    l.round(g, bar, c.bar, 3.5);
    if level > 0.0 {
        l.round(g, [bar[0], bar[1], (bar[2] * level as f64).max(7.0), bar[3]], if muted { c.held } else { rgb(accent(s), 0) }, 3.5);
    }
    if p.volume.is_some() {
        let text = if muted { t!("Muted") } else { t!("Volume {}%", (level * 100.0).round()) };
        l.raw(g, &text, 16.0, 600, soft, bar[0], 456.0, Align::Centre, bar[2], 1);
    }

    let playing = p.song.as_ref().is_some_and(|s| s.playing);
    for b in CONTROLS {
        let r = control_rect(b);
        let (on, held) = (b == at, b == Control::Mute && muted);
        let k = r[2];
        let back = match (on, held) {
            (true, _) => rgb(accent(s), 0),
            (_, true) => c.held,
            _ => c.knob,
        };
        l.round(g, r, back, k / 2.0);
        let icon = match b {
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
const GUIDE_ROW: f64 = GUIDE_H / GUIDE_ROWS as f64;

pub(crate) fn hex(c: u32) -> Rgba {
    rgb([(c >> 16) as u8, (c >> 8) as u8, c as u8], 0)
}

/// The power menu is laid out like the one of the Xbox 360: a tall white window with its choices at the bottom.
const POWER: [f64; 4] = [370.0, 50.0, 540.0, 518.0];
const POWER_HEAD: f64 = 50.0;
const POWER_ROW: f64 = 36.0;

/// Where the rows of the power menu start.
fn power_top(rows: usize) -> f64 {
    POWER[1] + POWER[3] - rows as f64 * POWER_ROW
}

/// The power menu or a question, with nothing of the Guide around it.
fn window(l: &mut Layer, s: &State, gd: &Guide, now: f64) {
    let (t, gone) = (now - gd.opened, gd.closing.map_or(0.0, |c| now - c));
    let full = Group { x: 0.0, y: 0.0, s: 1.0, a: Ease::CubicOut.at(t / 0.110) * (1.0 - Ease::SineIn.at(gone / 0.165)), clip: HUGE };
    // What is behind it stays in view, as it did there.
    l.fill(&full, HUGE, [0.0, 0.0, 0.0, 0.40]);
    let g = &full.zoomed(0.92 + 0.08 * Ease::CubicOut.at(t / OPENING), 640.0, 306.0);
    let strong = s.settings.high_contrast;
    // It was always light, whatever the colours of the Guide are.
    let (page, ink, soft, line) = if strong { (hex(0), WHITE, WHITE, grey(1.0, 0.6)) } else { (hex(0xFBFCFC), hex(0x4A4F54), hex(0x55595E), hex(0xDDE1E4)) };
    let [x, y, w, h] = POWER;
    l.shadow(g, [x + 5.0, y + 5.0, w, h], 16.0, 0.5);
    l.fill(g, POWER, page);
    if strong {
        l.fill(g, [x, y + POWER_HEAD - 2.0, w, 2.0], WHITE);
    } else {
        l.grad(g, [x, y, w, POWER_HEAD], hex(0xA3ABBD), hex(0x5F687E), [0.0, 1.0]);
        l.fill(g, [x, y, w, 1.0], grey(1.0, 0.5));
    }
    // The green ball with a question mark, or a yellow one that warns.
    let warns = gd.warns();
    let (rim, ball) = if warns { (hex(0xB57F00), hex(0xF2B705)) } else { (hex(0x4F8A12), hex(0x7DBB2A)) };
    l.round(g, [x + 13.0, y + 11.0, 28.0, 28.0], rim, 14.0);
    l.round(g, [x + 14.5, y + 12.0, 25.0, 24.0], ball, 12.0);
    l.round(g, [x + 18.0, y + 13.0, 18.0, 11.0], [1.0, 1.0, 1.0, 0.28], 5.5);
    l.raw(g, if warns { "!" } else { "?" }, 20.0, 600, WHITE, x + 13.0, y + 11.0, Align::Centre, 28.0, 1);
    l.text(g, s.guide_heading(), 23.0, 400, WHITE, x + 52.0, y + 9.0, Align::Left, w - 70.0, 1);
    let all = s.guide_rows();
    l.raw(g, &s.power_note(), 21.0, 400, soft, x + 26.0, y + POWER_HEAD + 22.0, Align::Left, w - 52.0, 5);
    let shown = all.len().min(GUIDE_ROWS);
    for (i, r) in all.iter().enumerate().skip(gd.top).take(GUIDE_ROWS) {
        let (y, on) = (power_top(shown) + (i - gd.top) as f64 * POWER_ROW, i == gd.row());
        l.fill(g, [x, y, w, 1.0], line);
        if on {
            l.fill(g, [x, y, w, POWER_ROW], rgb(accent(s), 0));
        }
        let side = if r.value.is_empty() { 0.0 } else { 170.0 };
        l.raw(g, &r.label, 20.0, 400, if on { WHITE } else { ink }, x + 26.0, y + 4.0, Align::Left, w - 52.0 - side, 1);
        l.raw(g, &r.value, 16.0, 400, if on { WHITE } else { soft }, x + w - 26.0 - side, y + 7.0, Align::Right, side, 1);
    }
    if all.len() > GUIDE_ROWS {
        // There are more than fit.
        let (h, n) = (GUIDE_ROWS as f64 * POWER_ROW, all.len() as f64);
        l.fill(g, [x + w - 6.0, power_top(GUIDE_ROWS) + h * gd.top as f64 / n, 4.0, h * GUIDE_ROWS as f64 / n], soft);
    }
    if strong {
        l.ring(g, POWER, WHITE, 0.0, 2.0);
    }
    let foot = &g.moved(0.0, y + h + 5.0 - HINT_Y);
    // They are written on whatever is behind, which may be a bright game.
    l.fill(g, [x, y + h, w, 32.0], if strong { hex(0) } else { [0.10, 0.11, 0.12, 0.92] });
    let back = if matches!(gd.inner, Some(Inner::Sure(_) | Inner::SignOut | Inner::Close)) { "Back" } else { "Close" };
    hints(l, foot, [x + 26.0, x + w - 26.0], &[("A", "Select"), ("B", back)]);
}

/// A card with someone to sign in as: their picture, and their name below it.
const JOIN: (f64, f64) = (150.0, 200.0);
const JOIN_GAP: f64 = 14.0;
const JOIN_EDGE: f64 = 28.0;

/// The window that `n` cards are in. It is as wide as they need, but never narrow.
fn join_window(n: usize) -> [f64; 4] {
    let (cols, rows) = (n.clamp(3, COLUMNS) as f64, n.div_ceil(COLUMNS).max(1) as f64);
    let (w, h) = (cols * (JOIN.0 + JOIN_GAP) - JOIN_GAP + 2.0 * JOIN_EDGE, POWER_HEAD + rows * (JOIN.1 + JOIN_GAP) - JOIN_GAP + 2.0 * JOIN_EDGE);
    [640.0 - w / 2.0, 320.0 - h / 2.0, w, h]
}

/// Where one of the `n` cards is. Fewer than fill the window are in the middle of it.
fn join_card(i: usize, n: usize) -> [f64; 4] {
    let [x, y, w, _] = join_window(n);
    let used = n.min(COLUMNS) as f64 * (JOIN.0 + JOIN_GAP) - JOIN_GAP;
    [x + (w - used) / 2.0 + (i % COLUMNS) as f64 * (JOIN.0 + JOIN_GAP), y + POWER_HEAD + JOIN_EDGE + (i / COLUMNS) as f64 * (JOIN.1 + JOIN_GAP), JOIN.0, JOIN.1]
}

/// Which controller it is about, as in the Guide. Without one it is the keyboard, and whoever is at it.
fn pad_sign(l: &mut Layer, s: &State, g: &Group, x: f64, y: f64, k: f64, pad: Option<u8>) {
    if pad.is_some() {
        return ring_of_light(l, s, g, (x + k / 2.0, y + k / 2.0), k / 2.0, (pad, None), 1.0);
    }
    l.round(g, [x, y, k, k], hex(0x4F8A12), k / 2.0);
    l.round(g, [x + k * 0.054, y + k * 0.036, k * 0.89, k * 0.86], hex(0x6FAE20), k * 0.43);
    l.tinted(g, [x + k * 0.2, y + k * 0.18, k * 0.6, k * 0.6], "icon:person".into(), WHITE);
}

/// A game asks who is playing: a card for everyone here, and one with a plus for someone new.
fn join(l: &mut Layer, s: &State, gd: &Guide, pics: Pictures, now: f64) {
    let (t, gone) = (now - gd.opened, gd.closing.map_or(0.0, |c| now - c));
    let full = Group { x: 0.0, y: 0.0, s: 1.0, a: Ease::CubicOut.at(t / 0.110) * (1.0 - Ease::SineIn.at(gone / 0.165)), clip: HUGE };
    // Xenia has a window open there that asks the same. Until that is gone it stays dark, also without the cards.
    l.fill(&full, HUGE, [0.0, 0.0, 0.0, 0.92]);
    let (came, left) = s.join_times();
    let (t, left) = (now - came.max(gd.opened), left.map_or(0.0, |t| now - t));
    let cards = Ease::CubicOut.at(t / 0.110) * (1.0 - Ease::SineIn.at(left / 0.140));
    let g = &Group { a: full.a * cards, ..full.zoomed(0.95 + 0.05 * Ease::CubicOut.at(t / 0.2) - 0.03 * Ease::SineIn.at(left / 0.140), 640.0, 320.0) };
    let strong = s.settings.high_contrast;
    let (page, card, ink, soft, edge) = if strong { (hex(0), hex(0), WHITE, WHITE, grey(1.0, 0.6)) } else { (hex(0xEEF1F2), WHITE, hex(0x33383C), hex(0x667076), hex(0xCBD2D6)) };
    let cards = s.join_cards();
    let r = join_window(cards.len());
    let [x, y, w, h] = r;
    l.shadow(g, [x + 5.0, y + 5.0, w, h], 16.0, 0.5);
    l.fill(g, r, page);
    if strong {
        l.fill(g, [x, y + POWER_HEAD - 2.0, w, 2.0], WHITE);
        l.ring(g, r, WHITE, 0.0, 2.0);
    } else {
        l.grad(g, [x, y, w, POWER_HEAD], hex(0xA3ABBD), hex(0x5F687E), [0.0, 1.0]);
        l.fill(g, [x, y, w, 1.0], grey(1.0, 0.5));
    }
    pad_sign(l, s, g, x + 11.0, y + 6.0, 38.0, s.join_pad());
    l.text(g, "Sign In", 23.0, 400, WHITE, x + 56.0, y + 9.0, Align::Left, w - 74.0, 1);

    // When nobody signs in, they go the way they are.
    let busy = s.join_waits() && s.join_times().1.is_none();
    // With the next controller, they come in from the side.
    let body = &g.moved(gd.shift.at(now), 0.0);
    // The one that is selected comes last, as it is over the others.
    let order = (0..cards.len()).filter(|&i| i != gd.row()).chain([gd.row()]);
    for (i, c) in order.filter_map(|i| Some((i, cards.get(i)?))) {
        let on = i == gd.row() && (!busy || s.join_chosen());
        let [x, y, w, h] = join_card(i, cards.len());
        // It grows while the frame of the last one is on its way out.
        let focus = if on { 1.0 - gd.nudge.at(now) / 5.0 } else { 0.0 };
        let g = &body.zoomed(1.0 + 0.045 * focus, x + w / 2.0, y + h / 2.0);
        l.shadow(g, [x + 2.0, y + 3.0, w, h], if on { 14.0 } else { 6.0 }, if on { 0.45 } else { 0.18 });
        l.fill(g, [x, y, w, h], if on { rgb(accent(s), 0) } else { card });
        let art = [x, y, w, w];
        let person = c.person.map(|i| (i, &s.people.list[i]));
        match person {
            Some((_, p)) => {
                let own = (p.id == s.people.current).then(|| pics("gamer")).flatten();
                gamer(l, s, g, art, own.or_else(|| p.picture.as_ref().map(|p| p.to_string_lossy().into_owned())));
                if p.linked().is_some() {
                    l.round(g, [x + w - 35.0, y + w - 35.0, 29.0, 29.0], hex(0x171D25), 14.5);
                    l.image(g, [x + w - 32.5, y + w - 32.5, 24.0, 24.0], "logo:steam".into());
                }
            }
            None => {
                l.fill(g, art, if strong { hex(0) } else { hex(0xDDE3E6) });
                l.tinted(g, [x + w * 0.29, y + w * 0.29, w * 0.42, w * 0.42], "icon:plus".into(), if on { rgb(accent(s), 0) } else { soft });
            }
        }
        // Whoever cannot be chosen steps back, and so does everyone else once somebody is.
        if c.held.is_some() || busy && !on {
            let c = if strong { hex(0) } else { page };
            l.fill(g, art, [c[0], c[1], c[2], 0.62]);
        }
        if c.held.is_some() {
            pad_sign(l, s, g, x + 5.0, y + 5.0, 36.0, c.held);
        }
        let name = person.map_or_else(|| t!("Create Profile"), |(i, _)| s.person_name(i));
        let quiet = c.held.is_some() || busy;
        let colour = if on { WHITE } else if quiet { soft } else { ink };
        l.raw(g, &name, 17.0, 600, colour, x + 6.0, y + w + if c.here { 4.0 } else { 13.0 }, Align::Centre, w - 12.0, 1);
        if c.here {
            l.text(g, "Signed in", 16.0, 400, if on { WHITE } else { soft }, x + 6.0, y + w + 25.0, Align::Centre, w - 12.0, 1);
        }
        if on {
            let c = if strong { YELLOW } else { rgb(accent(s), 0) };
            l.ring(&Group { a: g.a * focus, ..*g }, [x - 3.0, y - 3.0, w + 6.0, h + 6.0], c, 0.0, 3.0);
        } else {
            l.ring(g, [x, y, w, h], edge, 0.0, 1.0);
        }
    }

    let foot = &g.moved(0.0, y + h + 5.0 - HINT_Y);
    // It is written on whatever is behind, which may be a bright game.
    l.fill(g, [x, y + h, w, 32.0], if strong { hex(0) } else { [0.10, 0.11, 0.12, 0.92] });
    if busy {
        return l.text(g, "One moment", 16.0, 400, WHITE, x + JOIN_EDGE, y + h + 5.0, Align::Left, w - 2.0 * JOIN_EDGE, 1);
    }
    hints(l, foot, [x + JOIN_EDGE, x + w - JOIN_EDGE], &[("A", "Select"), ("B", s.join_back())]);
}

/// How far through the part from `a` to `b` this is, easing out.
fn stage(u: f64, a: f64, b: f64) -> f64 {
    let t = ((u - a) / (b - a)).clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// From 0 to 1, going a little past 1 on the way.
pub(crate) fn settle(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.4 * t.powi(3) + 1.4 * t.powi(2)
}

fn guide(l: &mut Layer, s: &State, pics: Pictures, now: f64) {
    let Some(gd) = &s.guide else { return };
    if s.joins() {
        return join(l, s, gd, pics, now);
    }
    let picture = guide_picture(s, pics);
    if gd.is_window() {
        return window(l, s, gd, now);
    }
    let u = anim::linear(now - gd.opened, OPENING);
    let gone = gd.closing.map_or(0.0, |c| anim::linear(now - c, CLOSING));
    let full = Group { x: 0.0, y: 0.0, s: 1.0, a: stage(u, 0.0, 0.45) * (1.0 - Ease::SineIn.at(gone / 0.9)), clip: HUGE };
    l.fill(&full, HUGE, [0.0, 0.0, 0.0, 0.90]);
    // It grows past its size a little and settles, and goes back the way it came.
    let grow = settle(u / 0.7);
    let g = &full.zoomed(0.80 + 0.20 * grow - 0.14 * Ease::CubicIn.at(gone), 640.0, 360.0).moved(0.0, 14.0 * Ease::CubicIn.at(gone));
    // The sections start out stacked in the middle and fan out to their places.
    let spread = stage(u, 0.05, 0.7) * (1.0 - 0.5 * Ease::CubicIn.at(gone));
    let head = stage(u, 0.2, 0.65);
    let top = &Group { a: g.a * head, ..g.moved(0.0, -18.0 * (1.0 - head)) };

    let light = hex(0xE8EAEB);
    l.text(top, "Guide", 23.0, 300, light, 305.0, 163.0, Align::Left, 110.0, 1);
    let x = 305.0 + (tr("Guide").chars().map(wide).sum::<f64>() * 23.0 + 9.0) * l.style.larger;
    l.text(top, s.guide_heading(), 23.0, 600, light, x, 163.0, Align::Left, 600.0 - x, 1);
    gamer(l, s, top, [616.0, 146.0, 48.0, 48.0], picture.filter(|_| !s.signed_out));
    l.raw(top, &s.clock, 21.0, 600, light, 790.0, 164.0, Align::Left, 115.0, 1);

    if let Some(n) = s.guide_pad() {
        ring_of_light(l, s, top, (924.0, 179.0), 19.0, (Some(n), None), 1.0);
    }

    if let Some(b) = s.guide_battery() {
        battery(l, top, b, s.battery_lit(now));
    }

    let x = gd.shift.at(now);
    let body = g.moved(x, 0.0);
    let body = &Group { a: g.a * (1.0 - 0.28 * Ease::SineIn.at(gone / 0.6)) * (1.0 - 0.08 * (x / 26.0).abs()), ..body };
    // How far a section still is from its place.
    let fan = |x: f64, w: f64| (640.0 - (x + w / 2.0)) * (1.0 - spread);

    let c = shades(s);
    for p in 0..PAGES {
        let (x, w) = guide_column(p, gd.page);
        let body = &body.moved(fan(x, w), 0.0);
        let r = [x, GUIDE_Y, w, GUIDE_H];
        // The nearest strip on each side stands out from those further away.
        let (back, ink) = match p as isize - gd.page as isize {
            0 => (c.page, c.ink),
            -1 => c.strips[0],
            1 => c.strips[1],
            _ => c.strips[2],
        };
        l.fill(body, r, back);
        if p != gd.page {
            l.fill(body, [x + w - 1.0, GUIDE_Y, 1.0, GUIDE_H], c.edge);
            l.tinted(body, r, side(s, p), ink);
        }
    }

    let (x, w) = guide_column(gd.page, gd.page);
    let body = &body.moved(fan(x, w), 0.0);
    if gd.page == MUSIC && gd.inner.is_none() {
        player(l, s, body, gd.control, now);
    }
    let all = s.guide_rows();
    for (i, r) in all.iter().enumerate().skip(gd.top).take(GUIDE_ROWS) {
        let y = GUIDE_Y + (i - gd.top) as f64 * GUIDE_ROW;
        let on = i == gd.row();
        let late = (i - gd.top) as f64 * 0.055;
        let here = stage(u, 0.25 + late, 0.62 + late);
        // They slide in from the left edge of their section, not from beyond it.
        let body = &Group { a: body.a * here, ..body.within([x, GUIDE_Y, w, GUIDE_H]).moved(-34.0 * (1.0 - here), 0.0) };
        if on {
            l.fill(body, [x, y, w, GUIDE_ROW], rgb(accent(s), 0));
        }
        if i + 1 < gd.top + GUIDE_ROWS {
            l.fill(body, [x, y + GUIDE_ROW - 1.0, w, 1.0], c.line);
        }
        let y = y + (GUIDE_ROW - 42.0) / 2.0;
        let ink = if on { WHITE } else { c.ink };
        let g = &body.moved(if on { gd.nudge.at(now) } else { 0.0 }, 0.0);
        let room = if r.value.is_empty() { 420.0 } else { 240.0 };
        l.raw(g, &r.label, 20.0, 600, ink, x + 18.0, y + 7.0, Align::Left, room, 1);
        l.raw(g, &r.value, 20.0, 400, ink, x + 265.0, y + 7.0, Align::Right, 180.0, 1);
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
    let low = stage(u, 0.45, 0.9);
    let foot = &Group { a: body.a * low, ..body.moved(0.0, 535.0 - HINT_Y + 12.0 * (1.0 - low)) };
    let back = if gd.inner.is_some() { "Back" } else if gd.over_game && s.in_front().is_some_and(|o| !o.app) { "Back to game" } else { "Close" };
    let all = [("A", "Select"), ("B", back), ("X", if s.signed_out { "Sign In" } else { "Sign Out" }), ("Y", "Home")];
    hints(l, foot, [305.0, 975.0], &all[..if gd.inner.is_none() { 4 } else { 2 }]);
}

/// The part of the screen that a message can take up, with its shadow.
pub const NOTICE_AREA: [f64; 4] = [60.0, 550.0, 1160.0, 124.0];
/// The middle of it, from the top.
const NOTICE_Y: f64 = 610.0;
const NOTICE_H: f64 = 64.0;

/// News alone, for its own small window over a game.
pub fn build_notice(s: &State, now: f64) -> Layers {
    let mut out = layers(s);
    if s.shows_news() {
        notice(&mut out[0], s, now);
    }
    out
}

fn toast(over: &mut Layer, s: &State, now: f64) {
    if !(s.apart && s.shows_news()) {
        notice(over, s, now);
    }
}

fn notice(l: &mut Layer, s: &State, now: f64) {
    let Some(n) = &s.toast else { return };
    let look = n.look(now);
    if look.circle <= 0.0 {
        return;
    }
    let larger = l.style.larger;
    let page = measure(&n.title, &n.text, larger);
    let (h, mut w) = (page.h, page.w);
    if let Some((was, _)) = &n.was {
        let before = measure(was, "", larger).w;
        w = before + (w - before) * n.resized(now);
    }
    let wide_now = h + (w - h) * look.open;
    let g = &Group { x: 0.0, y: 0.0, s: 1.0, a: look.circle.min(1.0), clip: HUGE }.zoomed(look.circle, 640.0, NOTICE_Y);
    let (x, y) = (640.0 - wide_now / 2.0, NOTICE_Y - h / 2.0);
    let pill = [x, y, wide_now, h];
    // As round as what it is of, unlike that of a tile.
    let soft = 11.0;
    l.push(g, [x - soft, y - soft + 4.0, wide_now + 2.0 * soft, h + 2.0 * soft], [0.0, 0.0, 0.0, 0.42], [0.0, 0.0, 0.0, 0.42], [(1.8 * soft * g.s) as f32, 1.0], h / 2.0 + soft, Kind::Light, None);
    if s.settings.high_contrast {
        l.round(g, pill, [0.0, 0.0, 0.0, 1.0], h / 2.0);
    } else {
        l.push(g, pill, grey(0.34, 1.0), grey(0.19, 1.0), [0.0, 1.0], h / 2.0, Kind::Fill, None);
    }
    l.ring(g, pill, grey(if s.settings.high_contrast { 1.0 } else { 0.80 }, 1.0), h / 2.0, 1.5);
    let player = match n.about {
        About::Answer => None,
        About::Pad(n) => Some(n),
        About::Achievement(player) => player,
        About::Trophy(_) => None,
    };
    let grade = if let About::Trophy(g) = n.about { g } else { None };
    ring_of_light(l, s, g, (x + h / 2.0, NOTICE_Y), h / 2.0 - 3.5, (player, grade), look.light);
    if look.words > 0.0 {
        // Words never reach past the end of what is there of it.
        let g = &Group { a: g.a * look.words, ..g.within([x + h, y, (wide_now - h - 12.0).max(0.0), h]) };
        let (left, room) = (640.0 - w / 2.0 + h + 16.0, w - h - 40.0);
        let size = page.size;
        // The middle of a line is this far below the top of it, whatever the size of the letters is.
        let mut line = |text: &str, middle: f64| l.raw(g, text, size, 400, WHITE, left, middle - size * 0.68, Align::Left, room, 1);
        if page.wraps {
            let top = NOTICE_Y - size * 1.345 * larger + size * (larger - 1.0) * 0.665;
            // As many lines as become two of them with letters of this size.
            l.raw(g, &n.title, size, 400, WHITE, left, top, Align::Left, room, (2.0 * larger).ceil() as usize);
        } else if n.text.is_empty() {
            line(&n.title, NOTICE_Y);
        } else {
            let half = size * 0.62 * larger;
            line(&n.title, NOTICE_Y - half);
            line(&n.text, NOTICE_Y + half);
        }
    }
}

/// How a message is laid out.
struct Page {
    w: f64,
    h: f64,
    size: f64,
    /// One text that needs two lines.
    wraps: bool,
}

fn measure(title: &str, text: &str, larger: f64) -> Page {
    /// Up to here, one line is easy to read.
    const LONG: f64 = 760.0;
    let long = |t: &str, size: f64| t.chars().map(wide).sum::<f64>() * size * 1.04 * larger;
    let wraps = text.is_empty() && long(title, 22.0) > LONG;
    // Both lines are alike, as they were there.
    let two = wraps || !text.is_empty();
    let size = if two { 20.0 } else { 22.0 };
    // Words do not break exactly in the middle.
    let words = if wraps { long(title, size) * 0.5 + 60.0 } else { long(title, size).max(long(text, size)) };
    // Larger letters need more room, above all two lines of them.
    let h = NOTICE_H * if two { 0.4 + 0.6 * larger } else { 1.0 };
    Page { w: (h + 16.0 + words + 32.0).clamp(300.0, 1040.0), h, size, wraps }
}

/// The arc of each player, counted clockwise from the top, in a ring of four as on the console.
const QUARTER_OF: [u8; 4] = [3, 0, 2, 1];
/// The same in a ring of eight. The first four are in the quarter that they have in the other one, and the
/// next four are beside them.
const ARC_OF: [u8; crate::notice::PLAYERS] = [7, 0, 4, 3, 6, 1, 5, 2];

/// The kind of ring, and which of its arcs is lit. It has four arcs, and eight once there are more
/// controllers than that, or if it is about one with a higher number.
fn arcs(pads: Option<Pads>, player: Option<u8>) -> (Kind, Option<u8>) {
    let pads = pads.unwrap_or_default();
    let place = player.and_then(|n| n.checked_sub(1)).map(usize::from);
    let four = pads.iter().flatten().count() <= 4 && pads[4..].iter().all(Option::is_none) && place.is_none_or(|n| n < 4);
    let (kind, all) = if four { (Kind::Quarters, &QUARTER_OF[..]) } else { (Kind::Arcs, &ARC_OF[..]) };
    (kind, place.and_then(|n| all.get(n)).copied())
}

/// A small battery next to the ring of light, with up to three bars, and a bolt over them for one on a cable. Of an almost
/// empty one the bar goes on and off: `lit`.
fn battery(l: &mut Layer, g: &Group, b: Battery, lit: bool) {
    let (light, red, green, dark) = (hex(0xE8EAEB), hex(0xF0342B), hex(0x6CCB1F), [0.05, 0.05, 0.05, 1.0]);
    let (bars, colour) = match b {
        Battery::Unknown => return,
        Battery::Wired => (0, light),
        Battery::Level(0) | Battery::Charging(0) => (lit as u8, red),
        Battery::Level(1) | Battery::Charging(1) => (1, red),
        Battery::Level(n @ (2 | 3)) | Battery::Charging(n @ (2 | 3)) => (n, light),
        Battery::Level(_) | Battery::Charging(_) => (3, green),
    };
    l.fill(g, [950.0, 172.0, 28.0, 14.0], light);
    l.fill(g, [978.0, 176.0, 3.0, 6.0], light);
    l.fill(g, [952.0, 174.0, 24.0, 10.0], dark);
    for i in 0..bars {
        l.fill(g, [953.0 + i as f64 * 8.0, 175.0, 6.0, 8.0], colour);
    }
    if b.on_cable() {
        let bolt = [954.0, 169.0, 20.0, 20.0];
        l.tinted(g, bolt, "icon:bolt-edge".into(), dark);
        l.tinted(g, bolt, "icon:bolt".into(), hex(0xFFD21F));
    }
}

/// What a trophy is made of, where the light falls on it.
pub(crate) fn metal(g: Grade) -> Rgba {
    match g {
        Grade::Bronze => [0.90, 0.56, 0.32, 1.0],
        Grade::Silver => [0.80, 0.82, 0.86, 1.0],
        Grade::Gold => [1.0, 0.80, 0.22, 1.0],
        Grade::Platinum => [0.62, 0.86, 1.0, 1.0],
    }
}

/// The ring of light around a ball with the mark of RX360, or around one of the metal of a trophy. The arc of the player
/// is lit, or all of them if it is for everyone. `light` goes from 0, when it is still dark, to 1, and is above that while it flashes.
fn ring_of_light(l: &mut Layer, s: &State, g: &Group, (x, y): (f64, f64), r: f64, (player, grade): (Option<u8>, Option<Grade>), light: f64) {
    /// For the shader, this is every arc of either ring.
    const ALL: f32 = 8.0;
    let (lit, dark) = ([0.54, 0.89, 0.12], if s.settings.high_contrast { 0.36 } else { 0.50 });
    let (kind, arc) = arcs(s.pads, player);
    let square = |k: f64| [x - k, y - k, 2.0 * k, 2.0 * k];
    let on = light.min(1.0) as f32;
    l.push(g, square(r), grey(0.05, 1.0), grey(0.15, 1.0), [0.0, 1.0], r, Kind::Fill, None);
    let lit = lit.map(|c: f32| dark + (c - dark) * on);
    l.push(g, square(r), [lit[0], lit[1], lit[2], 1.0], grey(dark, 1.0), [(light * 0.62) as f32, arc.map_or(ALL, f32::from)], r, kind, None);
    let ball = r * 0.63;
    if let Some(grade) = grade {
        let [red, green, blue, _] = metal(grade);
        let part = |k: f32| [red * k, green * k, blue * k, 1.0];
        l.push(g, square(ball), part(1.0), part(0.42), [0.0, 1.0], ball, Kind::Orb, None);
        let k = ball * 0.62;
        let cup = |l: &mut Layer, down: f64, c: Rgba| l.tinted(g, [x - k, y - k + down, 2.0 * k, 2.0 * k], "icon:cup".into(), c);
        cup(l, ball * 0.06, [1.0, 1.0, 1.0, 0.55]);
        cup(l, 0.0, part(0.20));
        return;
    }
    l.push(g, square(ball), grey(0.97, 1.0), grey(0.42, 1.0), [0.0, 1.0], ball, Kind::Orb, None);
    // The mark is cut into the ball, and lit from inside.
    let k = ball * 0.76;
    let mark = |l: &mut Layer, down: f64, c: Rgba| l.tinted(g, [x - k, y - k + down, 2.0 * k, 2.0 * k], "icon:mark".into(), c);
    mark(l, ball * 0.05, grey(1.0, 0.75));
    mark(l, -ball * 0.03, [0.05, 0.12, 0.0, 0.8]);
    mark(l, 0.0, [0.20 + 0.10 * on, 0.36 + 0.24 * on, 0.05, 1.0]);
}

/// The key of the on-screen keyboard at this point.
fn key_hit(o: &Osk, x: f64, y: f64) -> Option<Hit> {
    let on = |k: &(Key, usize, usize, usize)| {
        let [l, t, w, h] = key_rect(*k);
        (l..l + w).contains(&x) && (t..t + h).contains(&y)
    };
    o.keys().find(on).map(|(_, r, c, _)| Hit::Key(r, c))
}

/// What is under a point given in design coordinates.
pub fn hit(s: &State, x: f64, y: f64, now: f64) -> Option<Hit> {
    if let Some(o) = s.osk.as_ref().filter(|_| s.join_typing()) {
        return key_hit(o, x, y);
    }
    if s.joins() {
        // While Xenia is told, it is decided.
        let n = if s.join_busy() { 0 } else { s.join_cards().len() };
        return (0..n).find(|&i| {
            let r = join_card(i, n);
            (r[0]..r[0] + r[2]).contains(&x) && (r[1]..r[1] + r[3]).contains(&y)
        }).map(Hit::GuideRow);
    }
    if let Some(g) = &s.guide {
        if g.is_window() {
            let n = s.guide_rows().len().min(GUIDE_ROWS);
            let i = (y - power_top(n)) / POWER_ROW;
            return (x >= POWER[0] && x < POWER[0] + POWER[2] && i >= 0.0 && i < n as f64).then_some(Hit::GuideRow(i as usize + g.top));
        }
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
        if p == MUSIC && g.inner.is_none() {
            let on = |c: &Control| {
                let [l, t, w, h] = control_rect(*c);
                x >= l && y >= t && x < l + w && y < t + h
            };
            return CONTROLS.into_iter().find(on).map(Hit::Control);
        }
        let row = ((y - GUIDE_Y) / GUIDE_ROW) as usize;
        return Some(row + g.top).filter(|&i| row < GUIDE_ROWS && i < s.guide_rows().len()).map(Hit::GuideRow);
    }
    if s.live.starting.is_some() {
        return None;
    }
    if s.question.is_some() {
        return screens::question_hit(s, x, y);
    }
    if let Some(o) = &s.osk {
        return key_hit(o, x, y);
    }
    if let Some(p) = &s.picker {
        let (x, y, up) = (x - PICK_X, y - PICK_Y, p.scroll.at(now));
        if x < 0.0 || !(0.0..PICK_H).contains(&y) {
            return None;
        }
        let i = match p.stage {
            Stage::Matches(_) => (y / PICK_ROW < LIST as f64 && x < PAGE[1] - PICK_X).then_some((y / PICK_ROW + up) as usize)?,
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
    use crate::state::tests::games;

    fn state(n: usize) -> State {
        let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
        s.set_games(games(n));
        s
    }

    #[test]
    fn white_letters_show_on_every_brand() {
        for b in &crate::brands::BRANDS {
            let c = under_white(b.colour);
            assert!(contrast_with_white(c) >= 4.5, "{}", b.name);
            // Those that were dark enough stay exactly as they are.
            assert!(c == b.colour || contrast_with_white(b.colour) < 4.5, "{}", b.name);
        }
        assert_eq!(under_white([255, 255, 255]).map(|v| v < 130), [true; 3]);
    }

    #[test]
    fn a_long_message_gets_a_second_line_and_stays_in_its_window() {
        let short = measure("Controller 1 connected", "", 1.0);
        assert!(!short.wraps && short.w < 460.0 && short.h == NOTICE_H);
        let long = "Windows did not allow that. It may be running as administrator, or somebody else has it open";
        for larger in [1.0, 1.15, 1.3] {
            let p = measure(long, "", larger);
            assert!(p.wraps && p.w < 1000.0, "{larger}: {}", p.w);
            // With its shadow, also while it is a little too wide at first.
            assert!(p.w * 1.08 + 22.0 < NOTICE_AREA[2] && NOTICE_Y + p.h / 2.0 + 15.0 < NOTICE_AREA[1] + NOTICE_AREA[3] && NOTICE_Y - p.h / 2.0 - 7.0 > NOTICE_AREA[1]);
        }
        assert!(!measure("Achievement unlocked", long, 1.0).wraps, "that has two lines already");
    }

    #[test]
    fn a_battery_has_the_bars_and_the_bolt_it_should() {
        let g = Group { x: 0.0, y: 0.0, s: 1.0, a: 1.0, clip: HUGE };
        let drawn = |b, lit| {
            let mut l = Layer::default();
            battery(&mut l, &g, b, lit);
            let bolt = l.quads.iter().filter(|q| q.image.is_some()).count();
            let bars: Vec<_> = l.quads.iter().skip(3).filter(|q| q.image.is_none()).map(|q| q.from).collect();
            assert!(bars.windows(2).all(|w| w[0] == w[1]));
            let colour = bars.first().map_or("none", |c| if c[0] > 0.8 && c[1] > 0.8 { "white" } else if c[0] > c[1] { "red" } else { "green" });
            (bars.len(), colour, bolt > 0)
        };
        let steps = [(1, "red"), (1, "red"), (2, "white"), (3, "white"), (3, "green")];
        for (i, (n, colour)) in steps.into_iter().enumerate() {
            assert_eq!(drawn(Battery::Level(i as u8), true), (n, colour, false));
            assert_eq!(drawn(Battery::Charging(i as u8), true), (n, colour, true));
        }
        assert_eq!([0, 1].map(|n| drawn(Battery::Level(n), false).0), [0, 1], "only the one that is almost empty goes off");
        assert_eq!(drawn(Battery::Wired, true), (0, "none", true));
        assert_eq!(drawn(Battery::Unknown, true), (0, "none", false));
    }

    #[test]
    fn the_ring_has_eight_arcs_only_if_four_are_not_enough() {
        let pads = |all: &[usize]| Some(std::array::from_fn(|i| all.contains(&(i + 1)).then_some(Battery::Wired)));
        // Nobody can press anything on a controller before it is known, but the keyboard is always there.
        assert_eq!(arcs(None, None), (Kind::Quarters, None));
        let four = pads(&[1, 2, 3, 4]);
        assert_eq!([1, 2, 3, 4].map(|n| arcs(four, Some(n))), [3, 0, 2, 1].map(|a| (Kind::Quarters, Some(a))));
        let five = pads(&[1, 2, 3, 4, 5]);
        assert_eq!([1, 2, 5].map(|n| arcs(five, Some(n))), [7, 0, 6].map(|a| (Kind::Arcs, Some(a))));
        assert_eq!(arcs(pads(&[1, 2, 3, 4, 5, 6, 7, 8]), None), (Kind::Arcs, None));
        // A ring of four has no place for the fifth, even if it is the only one or has just gone.
        assert_eq!((arcs(pads(&[6]), Some(6)), arcs(four, Some(5))), ((Kind::Arcs, Some(1)), (Kind::Arcs, Some(6))));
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
                let name = side(&s, p);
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
    fn the_power_menu_is_apart_from_the_guide() {
        let mut s = state(10);
        s.power_press(true, 1.0);
        let drawn = build_overlay(&s, &|_| None, 2.0);
        assert!(!drawn[0].quads.iter().any(|q| q.image.as_ref().is_some_and(|i| i.path.starts_with("side:"))));
        assert!(!drawn[0].texts.iter().any(|t| t.s == "Guide"));
        // Its rows can be clicked where they are drawn, also when it asks.
        for sure in [false, true] {
            if sure {
                s.click(Hit::GuideRow(4), 3.0);
            }
            let drawn = build_overlay(&s, &|_| None, 4.0);
            for (i, r) in s.guide_rows().iter().enumerate() {
                let t = drawn[0].texts.iter().find(|t| t.s == r.label && t.size == 20.0).unwrap();
                assert_eq!(hit(&s, 640.0, t.y as f64 + 10.0, 5.0), Some(Hit::GuideRow(i)), "{}", r.label);
            }
            assert_eq!(hit(&s, 320.0, 300.0, 5.0), None, "no sections beside it");
        }
    }

    #[test]
    fn the_guide_fans_out_from_the_middle_and_settles() {
        let mut s = state(10);
        s.guide_press(true, 10.0);
        let at = |ms: u32| {
            let drawn = build_overlay(&s, &|_| None, 10.0 + ms as f64 / 1000.0);
            let strips: Vec<Quad> = drawn[0].quads.iter().filter(|q| q.image.as_ref().is_some_and(|i| i.path.starts_with("side:"))).cloned().collect();
            let row = drawn[0].texts.iter().find(|t| t.s == "Home" && t.size == 20.0).map(|t| t.colour[3]);
            assert_eq!(strips.len(), PAGES - 1, "every section is there after {ms} ms");
            let (l, r) = (strips[0].rect, strips[PAGES - 2].rect);
            assert!((l[0] + r[0] + r[2] - 1280.0).abs() < 0.01, "centred");
            (r[0] + r[2] - l[0], strips[0].from[3], row)
        };
        let (early, late) = (at(40), at(460));
        assert!(early.0 < late.0 && early.2.is_none_or(|a| a < early.1), "it opens out, and the rows follow");
        assert_eq!(late.2, Some(late.1), "all of it is there at the end");
        assert!(s.guide_moving(10.3) && !s.guide_moving(10.5));
    }

    #[test]
    fn the_guide_covers_letters_of_what_is_behind_it() {
        let mut s = state(3);
        s.use_item(crate::settings::Item::ClearRecent, 1.0);
        s.guide_press(false, 2.0);
        let drawn = build(&s, &|_| None, 5.0);
        let layer_of = |text: &str| drawn.iter().position(|l| l.texts.iter().any(|t| t.s == text)).unwrap();
        assert!(layer_of("Clear history?") < layer_of("Home"), "letters of one layer are all over its quads");
        // Only what comes and goes for a moment is above it.
        let cover = &drawn[LAYERS - 2].quads[0];
        assert_eq!((layer_of("Home"), cover.rect), (LAYERS - 2, HUGE), "it darkens all that is under it");
    }

    #[test]
    fn the_guide_is_light_or_dark_like_windows() {
        let mut s = state(3);
        let bright = |s: &State| shades(s).page[0] > 0.5;
        assert!(bright(&s));
        s.dark = true;
        assert!(!bright(&s));
        // A theme leaves that alone.
        for _ in 0..crate::looks::built_in().len() {
            s.change_item(crate::settings::Item::Theme, true, 1.0);
            assert_eq!(s.settings.guide_colours, GuideColours::System);
        }
        for (one, dark) in [(GuideColours::Light, false), (GuideColours::Dark, true)] {
            s.settings.guide_colours = one;
            for windows in [false, true] {
                s.dark = windows;
                assert_eq!(bright(&s), !dark);
            }
        }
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
        assert_eq!(hit(&s, 400.0, 330.0, 6.5), None, "nothing to click on the launch screen");
        s.live.starting = None;
        s.input(Action::Details, 7.0);
        assert_eq!(hit(&s, 400.0, 330.0, 8.0), Some(Hit::Row(0)));
        assert_eq!(hit(&s, 400.0, 370.0, 8.0), Some(Hit::Row(1)));
    }

    /// Goes through the whole launcher in German, looking for English that is left.
    /// Where each button is among the hints, by what is written on it, and what comes after it.
    fn hints_of(l: &Layer) -> Vec<(String, f64)> {
        l.texts.iter().filter(|t| t.y > HINT_Y - 4.0 && t.y < HINT_Y + HINT).map(|t| (t.s.clone(), t.x)).collect()
    }

    #[test]
    fn hints_are_in_one_order_and_in_line_with_what_is_above() {
        let words = |s: &State, now| {
            let out = build(s, &|_| None, now);
            let all = hints_of(&out[0]);
            assert!(all.windows(2).all(|w| w[0].1 <= w[1].1), "{all:?}");
            (all.iter().map(|x| x.0.clone()).collect::<Vec<_>>().join(" "), all[0].1)
        };
        let mut s = state(3);
        assert_eq!(words(&s, 3.0), ("A Select X Details Y My Games LB RB Switch section Settings".into(), HUB[0]));
        s.go_tab(2, 4.0);
        assert_eq!(words(&s, 6.0), ("A Select B Home X Details Y My Games LB RB Switch section Settings".into(), HUB[0]));
        s.open_shelf(Which::Games, 7.0);
        assert_eq!(words(&s, 9.0), ("A Play B Back X Details Y Artwork Search".into(), PAGE[0]));
        // The keyboard has its own, in the same place.
        s.input(Action::Options, 10.0);
        let out = build(&s, &|_| None, 12.0);
        assert!(hints_of(&out[0]).is_empty());
        assert_eq!(hints_of(&out[2]).iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["A", "Type", "B", "Close"]);
    }

    #[test]
    fn long_hints_stay_on_the_screen() {
        for (code, _) in crate::lang::LANGUAGES {
            crate::lang::choose(code, std::path::Path::new("none"));
            let mut s = state(3);
            s.settings.text_size = 130;
            s.go_tab(2, 1.0);
            let out = build(&s, &|_| None, 3.0);
            let last = out[0].texts.iter().filter(|t| t.y > HINT_Y - 8.0 && t.y < HINT_Y + HINT).max_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
            let end = last.x + last.s.chars().map(wide).sum::<f64>() * last.size * last.scale;
            assert!(end <= PAGE[1] + 1.0, "{code}: {} ends at {end}", last.s);
        }
        crate::lang::choose("en", std::path::Path::new("none"));
    }

    #[test]
    fn every_key_with_a_button_shows_it() {
        let mut s = state(3);
        s.open_shelf(Which::Games, 1.0);
        s.input(Action::Options, 2.0);
        let o = s.osk.clone().unwrap();
        for buttons in [Buttons::Xbox, Buttons::Playstation, Buttons::Nintendo] {
            s.settings.buttons = buttons;
            let out = build(&s, &|_| None, 4.0);
            for key in o.keys() {
                let [x, y, w, h] = key_rect(key);
                let inside = |px: f64, py: f64| px >= x && px < x + w && py >= y && py < y + h;
                let signs = out[2].quads.iter().filter(|q| q.kind == Kind::Ring && inside(q.rect[0], q.rect[1])).count();
                assert_eq!(signs, usize::from(key.0.button().is_some()), "{:?} with {buttons:?}", key.0);
                // The pointer finds it all over.
                assert_eq!(key_hit(&o, x + 1.0, y + h - 1.0), Some(Hit::Key(key.1, key.2)));
            }
        }
        assert_eq!(key_hit(&o, KEYS[0] - 1.0, KEYS_Y + 5.0), None);
    }

    #[test]
    fn everything_on_the_screen_is_translated() {
        use crate::{lang, settings::Page, state::tests::app};
        lang::choose("de", std::path::Path::new("none"));
        lang::MISSING.with_borrow_mut(|m| m.clear());
        let mut s = state(10);
        s.set_apps(vec![app("Paint", 5)]);
        s.monitors = ["1", "2"].map(|n| (n.into(), n.into())).into();
        let draw = |s: &State, t: f64| {
            let all = if s.guide.as_ref().is_some_and(|g| g.over_game) { build_overlay(s, &|_| None, t) } else { build(s, &|_| None, t) };
            // Nothing is too small to read from a sofa.
            // The letters on the signs of buttons are as large as the signs let them be.
            const SIGNS: [&str; 9] = ["A", "B", "X", "Y", "LB", "RB", "LT", "RT", "LS"];
            for x in all.iter().flat_map(|l| &l.texts).filter(|x| !SIGNS.contains(&x.s.as_str())) {
                assert!(x.size >= 15.99, "{} is only {} high", x.s, x.size);
            }
        };
        let mut t = 10.0;
        for tab in 0..s.layout.tabs.len() {
            s.go_tab(tab, t);
            for i in 0..s.layout.tabs[tab].tiles.len() {
                t += 1.0;
                s.set_focus(i, t);
                draw(&s, t + 0.5);
                // The details of a tile, and all that can be done there.
                s.input(Action::Details, t + 0.6);
                draw(&s, t + 0.9);
                s.screens.clear();
            }
        }
        for p in Page::ALL {
            for (n, &item) in p.items().iter().enumerate() {
                t += 30.0;
                let mut s = state(10);
                s.monitors = ["1", "2"].map(|n| (n.into(), n.into())).into();
                s.settings.language = "de".into();
                s.found_sounds = crate::audio::SoundSet::ELSEWHERE.into();
                s.open_page(p, t);
                (0..n).for_each(|_| s.input(Action::Down, t));
                for _ in 0..if s.show_item(item).steps { 40 } else { 1 } {
                    t += 1.0;
                    draw(&s, t);
                    s.input(Action::Activate, t);
                    draw(&s, t + 0.5);
                    if s.screens.len() != 1 || s.entry.is_some() || s.question.is_some() {
                        break;
                    }
                }
            }
        }
        // Achievements: without a key, while asking, when it fails, and with one that is secret.
        {
            use crate::achievements::{Achievement, Of, Reply};
            let mut s = state(10);
            s.open_achievements(Of::Steam(1), "G001".into(), t);
            draw(&s, t + 0.5);
            s.settings.steam_key = "0".repeat(32);
            s.look_for_achievements();
            draw(&s, t + 0.5);
            s.achievements_reply(Reply::Failed(Of::Steam(1), "This game has no achievements."), t);
            draw(&s, t + 0.5);
            let list = vec![Achievement { secret: true, ..Default::default() }, Achievement { unlocked: Some(1), players: Some(13), ..Default::default() }];
            s.achievements_reply(Reply::List { of: Of::Steam(1), list }, t);
            draw(&s, t + 0.5);
            s.input(Action::Details, t + 1.0);
            draw(&s, t + 1.5);
            s.screens.clear();
            s.open_all_achievements(t);
            draw(&s, t + 0.5);
            s.achievements_reply(Reply::AllGames(None), t);
            draw(&s, t + 0.5);
            s.set_games(vec![]);
            draw(&s, t + 0.5);
            // Xbox 360 games, with and without a key for Steam.
            let mut s = crate::xbox::menu::tests::ready();
            s.open_all_achievements(t);
            s.achievements_reply(Reply::Local(vec![(Of::Xbox(0x4D53_07E6), Some((1, 2)))]), t);
            draw(&s, t + 0.5);
            s.open_achievements(Of::Xbox(0x4D53_07E6), "Halo 3".into(), t);
            draw(&s, t + 0.5);
            for why in [crate::xbox::gpd::NOT_YET, crate::xbox::gpd::DAMAGED] {
                s.achievements_reply(Reply::Failed(Of::Xbox(0x4D53_07E6), why), t);
                draw(&s, t + 0.5);
            }
            let list = vec![Achievement { score: Some(10), unlocked: Some(1), ..Default::default() }, Achievement { score: Some(5), ..Default::default() }];
            s.achievements_reply(Reply::List { of: Of::Xbox(0x4D53_07E6), list }, t);
            draw(&s, t + 0.5);
        }
        // Trophies of a PS3 game, and of what each tells.
        {
            use crate::achievements::{Achievement, Of, Reply};
            let (mut s, of) = (crate::ps3::menu::tests::ready(), Of::Ps3(*b"BLUS30443"));
            s.open_achievements(of, "Iron Tide".into(), t);
            draw(&s, t + 0.5);
            let list = Grade::ALL.iter().flat_map(|g| [Some(1), None].map(|u| Achievement { grade: Some(*g), unlocked: u, ..Default::default() })).collect();
            s.achievements_reply(Reply::List { of, list }, t);
            draw(&s, t + 0.5);
            s.input(Action::Details, t + 1.0);
            draw(&s, t + 1.5);
            for g in Grade::ALL {
                s.toast = None;
                s.announce(crate::notice::Notice::trophy(Some(g), "Salt"), t);
                draw(&s, t + 2.0);
            }
        }
        // The Guide, over the dashboard and over a game.
        for over in [false, true] {
            let mut s = state(10);
            s.settings.launch_screen = false;
            s.live.open = vec![crate::play::Open { title: "G001".into(), target: Some("steam://rungameid/1".into()), windows: vec![1], ..Default::default() }];
            s.guide_press(over, t);
            for p in 0..PAGES {
                s.guide_page(p, t);
                draw(&s, t + 1.0);
            }
            s.power_press(over, t);
            for i in (0..s.guide_rows().len()).rev() {
                s.guide_row(i, t + 1.0);
                draw(&s, t + 1.0);
            }
            for _ in 0..4 {
                s.input(Action::Down, t + 1.0);
                s.input(Action::Activate, t + 1.0);
                draw(&s, t + 2.0);
                s.input(Action::Back, t + 2.0);
            }
            s.pad_off(false, t + 3.0);
            draw(&s, t + 4.0);
        }
        // Opening, signing in and leaving.
        {
            let mut s = state(10);
            s.start_opening(t);
            draw(&s, t + 1.0);
            s.signing_in(t);
            draw(&s, t + 0.5);
            draw(&s, t + 1.5);
            s.go(crate::interlude::Kind::Exiting, true, t + 3.0);
            s.go(crate::interlude::Kind::Exiting, true, t + 3.0);
            s.interlude = None;
            s.go(crate::interlude::Kind::Exiting, true, t + 4.0);
            draw(&s, t + 4.8);
        }
        // The very first start.
        {
            let mut s = state(10);
            s.welcome = true;
            s.steam_found(vec![crate::accounts::tests::account(1, "Ann")], Some(1));
            s.open_welcome(t);
            draw(&s, t + 1.0);
            // A new profile, and the accounts it can have.
            s.named_person("Zoe".into(), t + 1.0);
            for n in 0..crate::accounts::FORM.len() {
                if let Some(crate::shelf::Screen::Settings(_, l)) = s.screens.last_mut() {
                    l.sel = n;
                }
                draw(&s, t + 2.0);
            }
            s.open_accounts(true, t + 2.0);
            draw(&s, t + 3.0);
            s.newcomer = None;
            s.leave_screens(t + 3.0);
            s.welcome = false;
            s.adopt_steam();
            s.open_accounts(false, t + 3.0);
            draw(&s, t + 4.0);
            s.link_steam(None, t + 4.0);
            s.leave_screens(t + 4.0);
            draw(&s, t + 5.0);
            s.open_friends(t + 5.0);
            draw(&s, t + 6.0);
        }
        // Signing out from there, and what the Guide offers afterwards.
        {
            let mut s = state(10);
            s.people.list.push(crate::people::Person { id: "2".into(), ..Default::default() });
            s.guide_press(false, t);
            s.input(Action::Details, t + 1.0);
            draw(&s, t + 2.0);
            s.input(Action::Up, t + 2.0);
            s.input(Action::Activate, t + 2.0);
            for p in 0..PAGES {
                s.guide_page(p, t + 3.0);
                draw(&s, t + 4.0);
            }
            s.guide = None;
            draw(&s, t + 5.0);
        }
        // Lists with their menus, details of games and apps, profiles, friends and questions.
        for which in [Which::Games, Which::Apps, Which::Pins] {
            let mut s = state(10);
            s.set_apps(vec![app("Paint", 5)]);
            for _ in 0..2 {
                s.open_shelf(which, t);
                draw(&s, t + 1.0);
                for n in 0..3 {
                    s.click(Hit::Drop(n), t + 1.0);
                    draw(&s, t + 2.0);
                    s.input(Action::Back, t + 2.0);
                }
                s.input(Action::Activate, t + 3.0);
                draw(&s, t + 3.5);
                draw(&s, t + 20.0);
                s.live.starting = None;
                s.input(Action::Details, t + 21.0);
                draw(&s, t + 22.0);
                s.screens.clear();
                s.set_games(vec![]);
                s.set_apps(vec![]);
            }
        }
        let mut s = state(3);
        s.open_people(t);
        draw(&s, t + 1.0);
        s.open_friends(t);
        draw(&s, t + 2.0);
        s.settings.steam_key = "0".repeat(32);
        s.friends_reply(crate::friends::Reply::Online { friends: vec![crate::friends::Friend { name: "F0".into(), status: "Online", ..Default::default() }], total: 5 }, t);
        draw(&s, t + 3.0);
        s.screens.clear();
        s.ask_startup(t);
        draw(&s, t + 5.0);

        // Everything there is to ask and to set for Xbox 360 games.
        crate::xbox::menu::tests::show_all(|s, now| draw(s, now));
        crate::ps2::menu::tests::show_all(|s, now| draw(s, now));
        crate::ps3::menu::tests::show_all(|s, now| draw(s, now));

        let left = lang::MISSING.with_borrow(|m| m.clone());
        lang::choose("en", std::path::Path::new("none"));
        // Names, and what is the same in every language.
        const SAME: &[&str] = &[
            "", "20:45", "8:45 PM", "8-bit", "RX360", "PC", "Steam", "Windows", "Android", "Ubuntu", "KDE Ocean", "Steam Deck", "Xbox", "PlayStation", "Nintendo", "Discord", "Twitch", "Plex", "Spotify", "YouTube", "YouTube Music",
            "Netflix", "Prime Video", "Disney+", "Crunchyroll", "Apple Music", "SoundCloud", "Liner", "Microsoft Store", "VacuumTube",
            "Xbox 360", "Vulkan", "DirectX 12", "DirectX 11", "PS2", "PCSX2", "BIOS", "PS3", "RPCS3", "OpenGL",
        ];
        let left: Vec<_> = left.iter().filter(|t| !SAME.contains(&t.as_str()) && t.chars().count() > 1 && !t.starts_with('#')).collect();
        assert!(left.is_empty(), "{left:#?}");
    }
}
