//! Draws the screens that open over the dashboard, and finds what the pointer is over in them.
use crate::{
    achievements::{Achievement, GRID, Grade, Of, Stage as Asked},
    anim::Ease,
    friends::Stage,
    gamer::Cell,
    library::Game,
    lang::tr,
    lists::{EntryFor, FRIENDS, List, Purpose, ROWS},
    looks::{self, ACCENTS, Motion, THEMES},
    people::{CARDS, MOST, Welcome},
    play::{HINT, STARTING_IN, STARTING_OUT},
    settings::{Item, Page},
    scene::*,
    shelf::{COLUMNS, Details, Drop, GRID_H, MENU_ROWS, STRIP_X, Screen, Shelf, Which, source_name},
    state::{Hit, State},
    t,
};

/// Where a button above the covers is, and how far in what is chosen starts.
fn drop_rect(d: Drop) -> ([f64; 4], f64) {
    let (x, w, into) = match d {
        Drop::Sort => (0.0, 268.0, 82.0),
        Drop::Show => (278.0, 304.0, 94.0),
        Drop::View => (592.0, 168.0, 60.0),
        Drop::Add => (770.0, 200.0, 36.0),
        Drop::Find => return ([905.0, 60.0, 300.0, DROP_H], 38.0),
    };
    ([STRIP_X + x, DROP_Y, w, DROP_H], into)
}
/// An open menu is at least this wide.
const MENU_W: f64 = 180.0;
const DROP_Y: f64 = 112.0;
const DROP_H: f64 = 34.0;
const MENU_ROW: f64 = 38.0;
const LIST_X: f64 = PAGE[0];
const LIST_Y: f64 = 150.0;
const LIST_W: f64 = PAGE[1] - PAGE[0];
const LIST_ROW: f64 = 50.0;
const LOOK_W: f64 = 560.0;
const DETAIL_X: f64 = 390.0;
const DETAIL_Y: f64 = 318.0;
const DETAIL_W: f64 = 340.0;
const DETAIL_ROW: f64 = 40.0;
/// Rows of actions before they go on in a second column.
const DETAIL_ROWS: usize = 8;
const CARD: (f64, f64) = (370.0, 92.0);
const CARD_GAP: f64 = 10.0;
const ASK_W: f64 = 560.0;
const ASK_ROW: f64 = 46.0;

pub fn draw([l, top, over]: [&mut Layer; 3], s: &State, screen: &Screen, pics: Pictures, g: &Group, now: f64) {
    match screen {
        Screen::Shelf(v) => {
            shelf(l, top, s, v, g, now);
            menu(over, s, v, g, now);
        }
        Screen::Details(d) => details(l, s, d, g, now),
        Screen::Chooser(p, v) => chooser(l, s, p, v, &rise(g, v.opened, now), now),
        Screen::Friends(v) => friends(l, s, v, &rise(g, v.opened, now), now),
        Screen::Achievements(v) => achievements(l, s, v, &rise(g, v.opened, now), now),
        Screen::AllAchievements(v) => all_achievements(l, s, v, &rise(g, v.opened, now), now),
        Screen::Gamer(at, v) => pictures(l, s, *at, v, &rise(g, v.opened, now), now),
        Screen::People(v) => people(l, s, v, pics, &rise(g, v.opened, now)),
        Screen::Settings(p, v) => settings(l, s, *p, v, pics, &rise(g, v.opened, now), now),
    }
}

/// Screens that open over another one slide in a little.
fn rise(g: &Group, opened: f64, now: f64) -> Group {
    let e = Ease::CubicOut.at((now - opened) / 0.2);
    Group { a: g.a * e, ..g.moved(40.0 * (1.0 - e), 0.0) }
}

fn file(p: &std::path::Path) -> String {
    p.to_string_lossy().into_owned()
}

fn accent(s: &State) -> Rgba {
    rgb(crate::scene::accent(s), 0)
}

pub fn shelf(l: &mut Layer, top: &mut Layer, s: &State, v: &Shelf, g: &Group, now: f64) {
    let (title, empty, all) = match v.which {
        Which::Games => ("my games", "No games found. Install one in Steam, or add one that is on this PC.", s.games.is_empty()),
        Which::Apps => ("my apps", "No apps here.", s.apps.is_empty()),
        Which::Pins => ("my pins", "Nothing is pinned yet. Press X on a game or app, then choose Pin.", s.book.pins.is_empty()),
    };
    l.text(g, title, 44.0, 300, WHITE, STRIP_X, 44.0, Align::Left, 500.0, 1);
    for (i, d) in v.drops().iter().enumerate() {
        let ([x, y, w, h], into) = drop_rect(*d);
        let on = v.bar == Some(i);
        panel(l, s, g, [x, y, w, h], on, 0.36);
        if on && straight(s) {
            l.fill(g, [x, y + h - 2.0, w, 2.0], WHITE);
        }
        let (name, value) = s.drop_label(v.which, *d);
        if *d == Drop::Find {
            l.image(g, [x + 11.0, y + 8.0, 18.0, 18.0], "icon:search".into());
            if value.is_empty() {
                l.text(g, name, 17.0, 400, grey(1.0, 0.72), x + into, y + 5.0, Align::Left, w - into - 12.0, 1);
            } else {
                l.raw(g, &value, 17.0, 600, WHITE, x + into, y + 5.0, Align::Left, w - into - 12.0, 1);
            }
        } else if *d == Drop::Add {
            l.image(g, [x + 10.0, DROP_Y + 8.0, 18.0, 18.0], "icon:plus".into());
            l.raw(g, &value, 17.0, 600, WHITE, x + 36.0, DROP_Y + 5.0, Align::Left, w - 44.0, 1);
        } else {
            // Longer words take room from what is chosen.
            let into = into.max(20.0 + tr(name).chars().count() as f64 * 8.2 * s.settings.text_size as f64 / 100.0).min(w * 0.55);
            l.text(g, name, 17.0, 400, grey(1.0, 0.72), x + 12.0, DROP_Y + 5.0, Align::Left, into - 14.0, 1);
            l.raw(g, &value, 17.0, 600, WHITE, x + into, DROP_Y + 5.0, Align::Left, w - into - 32.0, 1);
            l.image(g, [x + w - 28.0, DROP_Y + 9.0, 16.0, 16.0], "icon:chevron".into());
        }
    }
    if v.view.is_empty() {
        let looking = if v.which == Which::Apps { s.scanning_apps } else { s.scanning };
        let msg = if looking && v.which != Which::Pins { "Looking on this PC" } else if all { empty } else if s.finds.contains_key(&v.which) { "Nothing has that in its name." } else { "Nothing matches. Choose something else under Show me." };
        l.text(g, msg, 22.0, 300, WHITE, STRIP_X, 300.0, Align::Left, 1100.0, 1);
    } else {
        l.raw(g, &t!("{} of {}", v.sel + 1, v.view.len()), 20.0, 300, WHITE, 1280.0 - STRIP_X - 300.0, DROP_Y + 4.0, Align::Right, 300.0, 1);
    }
    if let Some(r) = v.view.get(v.sel) {
        if v.grid { named(l, s, s.item(*r), r.app, g) } else { about(l, s, s.item(*r), r.app, g) }
    }
    // Only covers on screen are drawn, however large the library is.
    let (clip, from, to) = if v.grid {
        let y = v.place(0)[1];
        // Room for the selected one to grow, and no more: the buttons above are close.
        (Group { clip: g.rect([-4000.0, y - 10.0, 9280.0, GRID_H + 20.0]), ..*g }, -10.0, GRID_H + 10.0)
    } else {
        (*g, s.window[0] - STRIP_X - 20.0, s.window[0] + s.window[2] - STRIP_X + 20.0)
    };
    let scroll = v.scroll.at(now);
    let seen = v.between(scroll + from, scroll + to);
    for i in seen.clone() {
        let f = v.scales.get(&i).map_or(0.0, |t| ((t.at(now) - 1.0) / 0.07).clamp(0.0, 1.0));
        let l = if f > 0.0 { &mut *top } else { &mut *l };
        cover(l, s, &clip, s.item(v.view[i]), v.view[i].app, v.at(i, now), f);
    }
    let more = if v.grid { 2 * COLUMNS } else { 6 };
    for i in (seen.start.saturating_sub(more)..seen.start).chain(seen.end..(seen.end + more).min(v.view.len())) {
        if let Some(p) = &s.item(v.view[i]).cover {
            let [_, _, w, h] = face_rect(v.place(i));
            l.soon.push(ImageRef { path: file(p), w: w as u32, h: h as u32 });
        }
    }
    let back = ("B", if s.finds.contains_key(&v.which) { "Clear Search" } else { "Back" });
    let find = ("Start", "Search");
    if v.menu.is_some() {
        hints(l, g, PAGE, &[("A", "Choose"), ("B", "Close")]);
    } else if v.bar.is_some() {
        hints(l, g, PAGE, &[("A", "Open"), back, find]);
    } else {
        let app = v.view.get(v.sel).is_some_and(|r| r.app);
        hints(l, g, PAGE, &[("A", if app { "Open" } else { "Play" }), back, ("X", "Details"), ("Y", "Artwork"), find]);
    }
}

/// The whole name of the selected cover, which has little room in a grid, and the most important about it.
fn named(l: &mut Layer, s: &State, item: &Game, app: bool, g: &Group) {
    let [x, y, w, h] = [STRIP_X, 166.0 + GRID_H + 12.0, LIST_W, 38.0];
    panel(l, s, g, [x, y, w, h], false, if s.settings.high_contrast || !crate::scene::glassy(s) { 0.62 } else { 0.92 });
    let facts = [tr(source_name(item)).into_owned(), last_time(s, item, app)].into_iter().filter(|f| !f.is_empty()).collect::<Vec<_>>().join("   |   ");
    l.raw(g, &item.title, 22.0, 400, WHITE, x + 14.0, y + 4.0, Align::Left, w - 450.0, 1);
    l.raw(g, &facts, 17.0, 400, grey(1.0, 0.85), x + w - 414.0, y + 8.0, Align::Right, 400.0, 1);
}

/// What there is to say about the selected cover, in the space under a row of them.
fn about(l: &mut Layer, s: &State, item: &Game, app: bool, g: &Group) {
    let [x, y, w, h] = [STRIP_X, 502.0, LIST_W, 146.0];
    // Dark enough for white letters on any background. Glass lets more of it through.
    panel(l, s, g, [x, y, w, h], false, if s.settings.high_contrast || !crate::scene::glassy(s) { 0.62 } else { 0.92 });
    let of = crate::achievements::Of::target(&item.target).and_then(|of| *s.achievements.games.get(&of)?);
    let (x, w) = (x + 18.0, w - 36.0);
    let left = if of.is_some() { w - 330.0 } else { w };
    l.raw(g, &item.title, 26.0, 300, WHITE, x, y + 8.0, Align::Left, left, 1);
    l.raw(g, &facts_of(item), 17.0, 600, grey(1.0, 0.85), x, y + 46.0, Align::Left, left, 1);
    l.raw(g, &last_time(s, item, app), 17.0, 400, grey(1.0, 0.8), x, y + 70.0, Align::Left, left, 1);
    if let Some(p) = of {
        progress(l, s, g, [x + w - 300.0, y + 14.0, 300.0], p, false);
    }
    let words = item.info.as_ref().map_or("", |i| i.about.as_str());
    l.raw(g, words, 16.0, 400, grey(1.0, 0.92), x, y + 98.0, Align::Left, w, if s.settings.text_size > 100 { 1 } else { 2 });
}

/// Where it is from, what kind of game it is, who made it and when.
fn facts_of(item: &Game) -> String {
    let mut facts: Vec<String> = vec![if source_name(item).is_empty() { String::new() } else { tr(source_name(item)).into_owned() }];
    if let Some(i) = item.info.as_deref() {
        facts.extend([i.genres.iter().take(3).map(|g| tr(g)).collect::<Vec<_>>().join(", "), i.by.clone()]);
        facts.extend(i.year.map(|y| y.to_string()));
    }
    facts.retain(|f| !f.is_empty());
    facts.join("   |   ")
}

/// When it was last played or opened.
fn last_time(s: &State, item: &Game, app: bool) -> String {
    match (item.last_played, app) {
        _ if s.open_as(&item.target).is_some() => t!("Open now"),
        (0, true) => t!("Not opened from here yet"),
        (0, false) => t!("Not played yet"),
        (t, true) => t!("Last opened {}", ago(t, crate::library::unix_now())),
        (t, false) => t!("Last played {}", ago(t, crate::library::unix_now())),
    }
}

/// The picture on the card of a cover. The rest is for its title.
fn face_rect([x, y, w, _]: [f64; 4]) -> [f64; 4] {
    let edge = if w > 150.0 { 6.0 } else { 4.0 };
    let w = w - 2.0 * edge;
    [x + edge, y + edge, w, (w * 1.353).round()]
}

fn cover(l: &mut Layer, s: &State, g: &Group, game: &Game, app: bool, r: [f64; 4], focus: f64) {
    let [x, y, w, h] = r;
    let g = &g.zoomed(grown(s, focus), x + w / 2.0, y + h / 2.0);
    if focus > 0.0 {
        l.shadow(g, [x + 6.0, y + 6.0, w, h], 18.0, 0.42 * focus as f32);
    }
    let big = w > 150.0;
    // In a grid the size alone says too little about which one is selected.
    let on = !big && focus > 0.5;
    let round = if s.settings.high_contrast { 0.0 } else { s.settings.corners.radius() * if big { 0.6 } else { 0.4 } };
    l.round(g, r, if on { accent(s) } else { grey(0.957, 1.0) }, round);
    let f = face_rect(r);
    face(l, s, g, game, app, f, round * 0.7);
    if s.open_as(&game.target).is_some() {
        running(l, g, f[0] + 5.0, f[1] + f[3] - RUNNING - 6.0, f[2] - 10.0);
    }
    if s.book.pins.contains(&game.target) {
        let k = if big { 26.0 } else { 20.0 };
        let (px, py) = (f[0] + f[2] - k - k * 0.23, f[1] + k * 0.23);
        l.round(g, [px, py, k, k], [0.0, 0.0, 0.0, 0.6], k / 2.0);
        l.image(g, [px + k * 0.19, py + k * 0.19, k * 0.62, k * 0.62], "icon:pin".into());
    }
    let under = f[1] + f[3];
    if big {
        l.raw(g, &game.title, 16.0, 600, grey(0.33, 1.0), x + 12.0, under + 8.0, Align::Left, w - 24.0, 2);
    } else {
        l.raw(g, &game.title, 16.0, 600, if on { WHITE } else { grey(0.33, 1.0) }, x + 6.0, under + 5.0, Align::Left, w - 12.0, 1);
    }
    frame(l, s, g, r, round, focus);
}

/// The upright picture of a game or app: its cover, or else its icon or name on a colour.
fn face(l: &mut Layer, s: &State, g: &Group, game: &Game, app: bool, r: [f64; 4], round: f64) {
    let (a, b) = item_colours(s, game, app);
    l.slab(g, r, a, b, round);
    let [x, y, w, h] = r;
    match (&game.cover, &game.icon) {
        (Some(p), _) => l.photo(g, r, file(p), round),
        (None, Some(i)) => {
            let k = (w * 0.55).round();
            l.image(g, [x + (w - k) / 2.0, y + (h - k) / 2.0, k, k], file(i));
        }
        (None, None) if app => {
            let k = (w * 0.4).round();
            l.image(g, [x + (w - k) / 2.0, y + (h - k) / 2.0, k, k], "icon:grid".into());
        }
        (None, None) => {
            let size = if w > 150.0 { 22.0 } else { 16.0 };
            l.raw(g, &game.title, size, 300, WHITE, x + size * 0.55, y + size * 0.7, Align::Left, w - size * 1.1, 6)
        }
    }
}

fn menu(l: &mut Layer, s: &State, v: &Shelf, g: &Group, now: f64) {
    let Some(m) = &v.menu else { return };
    let e = Ease::CubicOut.at((now - m.opened) / 0.14);
    let g = &Group { a: g.a * e, ..g.moved(0.0, -10.0 * (1.0 - e)) };
    let rows = s.menu_rows(v.which, m.of);
    let ([x, _, w, _], _) = drop_rect(m.of);
    let w = w.max(MENU_W);
    let (y, h) = (DROP_Y + DROP_H + 2.0, rows.len().min(MENU_ROWS) as f64 * MENU_ROW);
    l.shadow(g, [x + 5.0, y + 5.0, w, h], 16.0, 0.5);
    l.fill(g, [x, y, w, h], hex(0xE9EEEE));
    for (i, (label, count, current)) in rows.iter().enumerate().skip(m.top).take(MENU_ROWS) {
        let ry = y + (i - m.top) as f64 * MENU_ROW;
        let on = i == m.sel;
        if on {
            l.fill(g, [x, ry, w, MENU_ROW], accent(s));
        }
        l.fill(g, [x, ry + MENU_ROW - 1.0, w, 1.0], hex(0xC0C8CA));
        let ink = if on { WHITE } else { hex(0x333638) };
        if *current {
            l.tinted(g, [x + 10.0, ry + 10.0, 18.0, 18.0], "icon:tick".into(), ink);
        }
        l.raw(g, label, 18.0, 600, ink, x + 36.0, ry + 6.0, Align::Left, w - 100.0, 1);
        l.raw(g, count, 16.0, 400, ink, x + w - 70.0, ry + 8.0, Align::Right, 56.0, 1);
    }
    if rows.len() > MENU_ROWS {
        let n = rows.len() as f64;
        l.fill(g, [x + w - 4.0, y + h * m.top as f64 / n, 3.0, h * MENU_ROWS as f64 / n], hex(0x7B878D));
    }
}

/// "3 days ago", from Unix seconds.
fn ago(then: u64, now: u64) -> String {
    let n = now.saturating_sub(then);
    match n {
        0..3600 => t!("just now"),
        3600..7200 => t!("1 hour ago"),
        7200..86_400 => t!("{} hours ago", n / 3600),
        86_400..172_800 => t!("1 day ago"),
        172_800..2_592_000 => t!("{} days ago", n / 86_400),
        2_592_000..5_184_000 => t!("1 month ago"),
        5_184_000..31_536_000 => t!("{} months ago", n / 2_592_000),
        31_536_000..63_072_000 => t!("1 year ago"),
        _ => t!("{} years ago", n / 31_536_000),
    }
}

fn detail_rect(i: usize) -> [f64; 4] {
    let (c, r) = (i / DETAIL_ROWS, i % DETAIL_ROWS);
    [DETAIL_X + c as f64 * (DETAIL_W + 12.0), DETAIL_Y + r as f64 * DETAIL_ROW, DETAIL_W, DETAIL_ROW - 4.0]
}

fn details(l: &mut Layer, s: &State, d: &Details, g: &Group, now: f64) {
    let Some(r) = s.find(&d.target) else { return };
    let item = s.item(r);
    let e = Ease::CubicOut.at((now - d.opened) / 0.3);
    // The background fills the window whatever its shape, and stays put while the rest slides in.
    let still = &Group { x: 0.0, y: 0.0, s: 1.0, a: g.a * e, clip: HUGE };
    let (a, b) = item_colours(s, item, r.app);
    let dark = |c: Rgba| [c[0] * 0.5, c[1] * 0.5, c[2] * 0.5, 1.0];
    l.grad(still, [-2000.0, -2000.0, 5280.0, 4720.0], dark(a), dark(b), [0.0, 1.0]);
    if let Some(p) = item.hero.as_ref().or(item.wide.as_ref()).filter(|_| !s.settings.high_contrast) {
        l.image(still, s.window, file(p));
    }
    l.fill(still, s.window, [0.0, 0.0, 0.0, 0.42]);
    l.grad(still, s.window, [0.0, 0.0, 0.0, 0.55], [0.0, 0.0, 0.0, 0.0], [1.0, 0.0]);
    l.grad(still, [-2000.0, 590.0, 5280.0, 80.0], [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.3], [0.0, 1.0]);
    l.fill(still, [-2000.0, 670.0, 5280.0, 2050.0], [0.0, 0.0, 0.0, 0.3]);
    l.backdrop = l.quads.len();

    let g = &rise(g, d.opened, now);
    let art = [STRIP_X, 122.0, 276.0, 414.0];
    l.shadow(g, [art[0] + 8.0, art[1] + 8.0, art[2], art[3]], 22.0, 0.6);
    let round = if s.settings.high_contrast { 0.0 } else { s.settings.corners.radius() * 0.6 };
    face(l, s, g, item, r.app, art, round);
    let open = s.open_as(&item.target).is_some();
    if open {
        running(l, g, art[0] + 9.0, art[1] + art[3] - RUNNING - 9.0, art[2] - 18.0);
    }

    l.raw(g, &item.title, 40.0, 300, WHITE, DETAIL_X, 108.0, Align::Left, 815.0, 1);
    l.raw(g, &facts_of(item), 17.0, 600, grey(1.0, 0.85), DETAIL_X, 166.0, Align::Left, 815.0, 1);
    let song = s.player.song.as_ref().filter(|p| p.playing && d.music);
    let sub = song.map_or_else(|| last_time(s, item, r.app), |p| t!("Playing now: {}", p.title));
    l.raw(g, &sub, 17.0, 400, grey(1.0, 0.7), DETAIL_X, 190.0, Align::Left, 815.0, 1);
    let about = item.info.as_ref().map(|i| i.about.as_str()).unwrap_or_default();
    l.raw(g, about, 17.0, 400, grey(1.0, 0.92), DETAIL_X, 222.0, Align::Left, 780.0, 3);

    for (i, (label, icon, _)) in s.details_rows(d).iter().enumerate() {
        let r = detail_rect(i);
        let on = i == d.sel;
        panel(l, s, g, r, on, 0.45);
        if on && straight(s) {
            l.fill(g, [r[0], r[1], 3.0, r[3]], WHITE);
        }
        l.image(g, [r[0] + 14.0, r[1] + 8.0, 20.0, 20.0], format!("icon:{icon}"));
        l.raw(g, label, 18.0, if i == 0 { 600 } else { 400 }, WHITE, r[0] + 46.0, r[1] + 5.0, Align::Left, r[2] - 56.0, 1);
    }
    hints(l, g, PAGE, &[("A", "Select"), ("B", "Back"), ("Y", "Artwork")]);
}

fn chooser(l: &mut Layer, s: &State, p: &Purpose, v: &List, g: &Group, now: f64) {
    let (title, hint) = match p {
        Purpose::AddGame => (t!("add a game"), "Choose a game that is on this PC. Covers are looked for by its name."),
        Purpose::AddApp => (t!("add an app"), "Every app Windows lists is in My Apps already. Add others here."),
        Purpose::Replace(id) => (t!("replace {}", tr(s.tile_label(id))), "Choose what its tile opens."),
        Purpose::XboxFolders => (t!("folders with games"), "Games in these folders are in My Games."),
        Purpose::Ps2Folders => (t!("folders with games"), "Games in these folders are in My Games."),
        Purpose::Ps3Folders => (t!("folders with games"), "Games in these folders are in My Games."),
        Purpose::Ps2Codes | Purpose::Ps3Codes => (t!("codes"), "They count from the next time you start the game."),
        Purpose::XboxProfile => (t!("xbox 360 profile"), "These are in Xenia already, with their saved games."),
        Purpose::Country => (t!("country"), "Some games ask the console where it is."),
        Purpose::Steam { .. } => (t!("steam account"), "Everyone who has used Steam on this PC. Sign in to Steam with another account once, and it is listed here too."),
        Purpose::GameLanguage => (t!("language of games"), "For games that have more than one."),
    };
    l.raw(g, &title, 44.0, 300, WHITE, LIST_X, 40.0, Align::Left, 900.0, 1);
    l.text(g, hint, 17.0, 400, grey(1.0, 0.8), LIST_X, 106.0, Align::Left, 1100.0, 1);
    let rows = s.choices(p);
    l.raw(g, &t!("{} of {}", v.sel + 1, rows.len()), 20.0, 300, WHITE, PAGE[1] - 300.0, 104.0, Align::Right, 300.0, 1);
    let up = v.scroll.at(now);
    let clip = &Group { clip: g.rect([0.0, LIST_Y - 2.0, 1280.0, LIST_ROW * ROWS as f64 + 2.0]), ..*g };
    for (i, c) in rows.iter().enumerate().skip(up as usize).take(ROWS + 1) {
        let y = LIST_Y + (i as f64 - up) * LIST_ROW;
        let on = i == v.sel;
        panel(l, s, clip, [LIST_X, y, LIST_W, LIST_ROW - 4.0], on, 0.3);
        l.image(clip, [LIST_X + 12.0, y + 8.0, 30.0, 30.0], c.icon.clone().unwrap_or("icon:grid".into()));
        l.raw(clip, &c.label, 20.0, 400, WHITE, LIST_X + 58.0, y + 9.0, Align::Left, 780.0, 1);
        l.text(clip, c.note, 16.0, 400, grey(1.0, 0.7), LIST_X + 850.0, y + 12.0, Align::Right, 250.0, 1);
    }
    if s.scanning_apps && !p.is_xbox() && !p.is_ps2() && !p.is_ps3() && !matches!(p, Purpose::Steam { .. }) {
        l.text(g, "Looking for more apps", 17.0, 400, grey(1.0, 0.8), PAGE[1] - 300.0, 660.0, Align::Right, 300.0, 1);
    }
    hints(l, g, PAGE, &[("A", "Choose"), ("B", "Back")]);
}

fn card_rect(i: usize, up: f64) -> [f64; 4] {
    let (w, h) = CARD;
    [LIST_X + (i % FRIENDS.0) as f64 * (w + CARD_GAP), LIST_Y + ((i / FRIENDS.0) as f64 - up) * (h + CARD_GAP), w, h]
}

fn friends(l: &mut Layer, s: &State, v: &List, g: &Group, now: f64) {
    let f = &s.friends;
    l.text(g, "friends", 44.0, 300, WHITE, LIST_X, 40.0, Align::Left, 500.0, 1);
    let line = |l: &mut Layer, n: usize, t: &str| l.text(g, t, 22.0, if n == 0 { 400 } else { 300 }, WHITE, LIST_X, 200.0 + n as f64 * 40.0, Align::Left, 1110.0, 1);
    match f.stage {
        Stage::NoKey | Stage::Refused => {
            line(l, 0, if f.stage == Stage::Refused { "Steam did not accept that key." } else { "To show who is online, Steam needs a key of your own. It is free." });
            line(l, 1, "1.  Press A to open Steam's website, and sign in.");
            line(l, 2, "2.  Register a key there. Any domain name will do, such as localhost.");
            line(l, 3, "3.  Copy the key, come back here and press X, or Ctrl+V.");
            line(l, 4, "The key stays on this PC. Do not show it to anyone.");
            return hints(l, g, PAGE, &[("A", "Open website"), ("B", "Back"), ("X", "Paste key")]);
        }
        Stage::NotLinked => {
            line(l, 0, if s.signed_out { "Sign in to see your friends." } else { "Link your Steam account to see your own friends here." });
            return hints(l, g, PAGE, &[("A", if s.signed_out { "Sign In" } else { "Link account" }), ("B", "Back")]);
        }
        Stage::Busy => line(l, 0, "Asking Steam who is online"),
        Stage::Failed(why) => line(l, 0, why),
        Stage::Ready if f.online.is_empty() => line(l, 0, "No one is online right now."),
        Stage::Ready => {}
    }
    if f.online.is_empty() {
        return hints(l, g, PAGE, &[("B", "Back")]);
    }
    l.raw(g, &t!("{} online of {}", f.online.len(), f.total), 20.0, 300, WHITE, LIST_X, 106.0, Align::Left, 400.0, 1);
    let up = v.scroll.at(now);
    let clip = &Group { clip: g.rect([0.0, LIST_Y - 4.0, 1280.0, (CARD.1 + CARD_GAP) * FRIENDS.1 as f64]), ..*g };
    for (i, p) in f.online.iter().enumerate().skip(up as usize * FRIENDS.0).take((FRIENDS.1 + 1) * FRIENDS.0) {
        let r = card_rect(i, up);
        let [x, y, w, h] = r;
        let on = i == v.sel;
        panel(l, s, clip, r, on, 0.38);
        l.image(clip, [x + 10.0, y + 10.0, h - 20.0, h - 20.0], p.avatar.as_ref().map_or("icon:person".into(), |p| file(p)));
        // Green while in a game, blue online, grey away: Steam's own colours.
        let dot = if p.game.is_some() { hex(0x90BA3C) } else if p.status == "Online" { hex(0x57CBDE) } else { hex(0x9AA3A8) };
        l.fill(clip, [x + h - 10.0, y + 10.0, 3.0, h - 20.0], dot);
        l.raw(clip, &p.name, 20.0, 600, WHITE, x + h + 4.0, y + 16.0, Align::Left, w - h - 14.0, 1);
        l.raw(clip, &p.game.clone().unwrap_or_else(|| tr(p.status).into_owned()), 16.0, 400, if on { WHITE } else { dot }, x + h + 4.0, y + 46.0, Align::Left, w - h - 14.0, 1);
    }
    let mut list = vec![("A", "Chat"), ("B", "Back"), ("Y", "Profile")];
    if f.online.get(v.sel).is_some_and(|f| f.join.is_some()) {
        list.push(("X", "Join game"));
    }
    hints(l, g, PAGE, &list);
}

const ACH_ROW: f64 = 68.0;

fn achievement_rect(i: usize, up: f64) -> [f64; 4] {
    [LIST_X, LIST_Y + (i as f64 - up) * ACH_ROW, LIST_W, ACH_ROW - 6.0]
}

/// From one row of pictures to the next.
const GRID_STEP: f64 = 84.0;

fn cell(i: usize, up: f64) -> [f64; 4] {
    let gap = 8.0;
    let w = (LIST_W - (GRID.0 - 1) as f64 * gap) / GRID.0 as f64;
    [LIST_X + (i % GRID.0) as f64 * (w + gap), LIST_Y + ((i / GRID.0) as f64 - up) * GRID_STEP, w, GRID_STEP - gap]
}

/// What stands in for achievements until Steam has told of them. Says whether that is all there is to show.
fn waiting(l: &mut Layer, g: &Group, stage: Asked) -> bool {
    let line = |l: &mut Layer, n: usize, t: &str| l.text(g, t, 22.0, if n == 0 { 400 } else { 300 }, WHITE, LIST_X, 200.0 + n as f64 * 40.0, Align::Left, 1110.0, 1);
    let mut list = vec![("B", "Back")];
    match stage {
        Asked::NoKey => {
            line(l, 0, "To show achievements, Steam needs a key of your own. It is free.");
            line(l, 1, "1.  Press A to open Steam's website, and sign in.");
            line(l, 2, "2.  Register a key there. Any domain name will do, such as localhost.");
            line(l, 3, "3.  Copy the key, come back here and press X, or Ctrl+V.");
            line(l, 4, "The key stays on this PC. Do not show it to anyone.");
            list.extend([("A", "Open website"), ("X", "Paste key")]);
        }
        Asked::Busy => line(l, 0, "Asking Steam about achievements"),
        Asked::Failed(why) => {
            line(l, 0, why);
            list.push(("X", "Try again"));
        }
        Asked::Ready => return false,
    }
    hints(l, g, PAGE, &list);
    true
}

/// How many are unlocked, over a bar that says the same.
fn progress(l: &mut Layer, s: &State, g: &Group, [x, y, w]: [f64; 3], (got, all): (u32, u32), on: bool) {
    l.raw(g, &t!("{} of {} unlocked", got, all), 20.0, 300, WHITE, x, y, Align::Right, w, 1);
    l.fill(g, [x, y + 30.0, w, 6.0], grey(1.0, 0.18));
    l.fill(g, [x, y + 30.0, w * got as f64 / all.max(1) as f64, 6.0], if on { WHITE } else { accent(s) });
}

/// The picture of an achievement, without its colours while it is locked.
fn badge(l: &mut Layer, g: &Group, r: [f64; 4], one: &Achievement) {
    match &one.icon {
        Some(p) if one.unlocked.is_some() => l.photo(g, r, file(p), 0.0),
        Some(p) => l.photo(g, r, format!("grey:{}", file(p)), 0.0),
        None => l.image(g, r, "icon:trophy".into()),
    }
}

/// A trophy in its metal.
fn cup(l: &mut Layer, g: &Group, r: [f64; 4], grade: Grade) {
    l.tinted(g, r, "icon:cup".into(), crate::scene::metal(grade));
}

/// Its name and what it is for, unless that is a secret.
fn words(one: &Achievement) -> (String, String) {
    if one.secret && one.unlocked.is_none() {
        return (tr("Secret achievement").into(), tr("Keep playing to unlock it.").into());
    }
    (one.name.clone(), one.about.clone())
}

/// How many players have it, what it is worth on the Xbox 360, or what kind of trophy it is on the PS3, and then whether that is few and when the user got it.
fn facts(one: &Achievement) -> (String, String) {
    let score = one.score.map(|n| format!("{n} G")).or_else(|| one.grade.map(|g| tr(g.name()).into_owned()));
    let players = one.players.map(|p| t!("{}.{}% of players", p / 10, p % 10)).or(score).unwrap_or_default();
    // Steam does not know when for some old ones.
    let when = one.unlocked.filter(|t| *t > 0).map(|t| ago(t, crate::library::unix_now()));
    (players, one.rare().then(|| tr("Rare").into_owned()).into_iter().chain(when).collect::<Vec<_>>().join("   |   "))
}

/// Letters of what is locked, on a dark row.
const LOCKED: Rgba = grey(0.82, 1.0);

fn achievements(l: &mut Layer, s: &State, v: &List, g: &Group, now: f64) {
    let a = &s.achievements;
    l.text(g, "achievements", 44.0, 300, WHITE, LIST_X, 40.0, Align::Left, 500.0, 1);
    let score = a.score().filter(|s| s.1 > 0 && a.stage == Asked::Ready).map(|(got, all)| format!("   |   {got} / {all} G")).unwrap_or_default();
    l.raw(g, &format!("{}{score}", a.title), 20.0, 600, grey(1.0, 0.85), LIST_X, 106.0, Align::Left, if matches!(a.of, Of::Ps3(_)) { 480.0 } else { 780.0 }, 1);
    if a.stage == Asked::Busy && !matches!(a.of, Of::Steam(_)) {
        // It is there in a moment, and Steam has nothing to do with it.
        return hints(l, g, PAGE, &[("B", "Back")]);
    }
    if waiting(l, g, a.stage) {
        return;
    }
    let done = a.list.iter().filter(|x| x.unlocked.is_some()).count();
    progress(l, s, g, [LIST_X + LIST_W - 300.0, 104.0, 300.0], (done as u32, a.list.len() as u32), false);
    // As the PS3 counts them: how many of each kind the user has.
    if matches!(a.of, Of::Ps3(_)) {
        for (i, grade) in Grade::ALL.into_iter().enumerate() {
            let x = LIST_X + LIST_W - 620.0 + i as f64 * 72.0;
            let n = a.list.iter().filter(|x| x.grade == Some(grade) && x.unlocked.is_some()).count();
            cup(l, g, [x, 104.0, 26.0, 26.0], grade);
            l.raw(g, &n.to_string(), 20.0, 600, WHITE, x + 32.0, 104.0, Align::Left, 40.0, 1);
        }
    }
    let up = v.scroll.at(now);
    if s.settings.achievements_grid {
        achievement_grid(l, s, v, g, up);
    } else {
        achievement_rows(l, s, v, g, up);
    }
    let all = [("B", "Back"), ("X", if s.settings.achievements_grid { "List" } else { "Grid" }), ("Y", "Open in Steam")];
    hints(l, g, PAGE, &all[..if matches!(a.of, Of::Steam(_)) { 3 } else { 2 }]);
}

fn achievement_rows(l: &mut Layer, s: &State, v: &List, g: &Group, up: f64) {
    let rows = crate::achievements::ROWS;
    let clip = &Group { clip: g.rect([0.0, LIST_Y - 4.0, 1280.0, ACH_ROW * rows as f64]), ..*g };
    for (i, one) in s.achievements.list.iter().enumerate().skip(up as usize).take(rows + 1) {
        let r = achievement_rect(i, up);
        let [x, y, w, h] = r;
        let (got, on) = (one.unlocked.is_some(), i == v.sel);
        panel(l, s, clip, r, on, 0.46);
        badge(l, clip, [x + 6.0, y + 6.0, h - 12.0, h - 12.0], one);
        if got {
            l.fill(clip, [x + h - 2.0, y + 8.0, 3.0, h - 16.0], if on { WHITE } else { accent(s) });
        } else {
            l.image(clip, [x + h, y + h / 2.0 - 11.0, 22.0, 22.0], "icon:lock".into());
        }
        let ink = if got || on { WHITE } else { LOCKED };
        let ((name, about), (players, more)) = (words(one), facts(one));
        l.raw(clip, &name, 20.0, 600, ink, x + h + 32.0, y + 7.0, Align::Left, w - h - 282.0, 1);
        l.raw(clip, &about, 16.0, 400, ink, x + h + 32.0, y + 32.0, Align::Left, w - h - 282.0, 1);
        let mut right = x + w - 236.0;
        if let Some(grade) = one.grade {
            cup(l, clip, [x + w - 37.0, y + 8.0, 21.0, 21.0], grade);
            right -= 28.0;
        }
        l.raw(clip, &players, 16.0, 600, ink, right, y + 9.0, Align::Right, 220.0, 1);
        l.raw(clip, &more, 16.0, 400, ink, x + w - 236.0, y + 32.0, Align::Right, 220.0, 1);
    }
}

/// All the pictures, with the words of the one that is chosen under them.
fn achievement_grid(l: &mut Layer, s: &State, v: &List, g: &Group, up: f64) {
    let list = &s.achievements.list;
    let clip = &Group { clip: g.rect([0.0, LIST_Y - 4.0, 1280.0, GRID_STEP * GRID.1 as f64]), ..*g };
    for (i, one) in list.iter().enumerate().skip(up as usize * GRID.0).take((GRID.1 + 1) * GRID.0) {
        let r = cell(i, up);
        let [x, y, w, h] = r;
        panel(l, s, clip, r, i == v.sel, 0.46);
        let k = h - 12.0;
        let side = [x + 6.0 + k + (w - k - 6.0 - 24.0) / 2.0, y + h / 2.0 - 12.0, 24.0, 24.0];
        if let (Some(_), Some(grade)) = (one.unlocked, one.grade) {
            badge(l, clip, [x + 6.0, y + 6.0, k, k], one);
            cup(l, clip, side, grade);
        } else if one.unlocked.is_some() {
            badge(l, clip, [x + (w - k) / 2.0, y + 6.0, k, k], one);
        } else {
            badge(l, clip, [x + 6.0, y + 6.0, k, k], one);
            l.image(clip, [x + 6.0 + k + (w - k - 6.0 - 20.0) / 2.0, y + h / 2.0 - 10.0, 20.0, 20.0], "icon:lock".into());
        }
    }
    let Some(one) = list.get(v.sel) else { return };
    let r = [LIST_X, LIST_Y + GRID_STEP * GRID.1 as f64 + 6.0, LIST_W, 116.0];
    let [x, y, w, h] = r;
    panel(l, s, g, r, false, 0.46);
    badge(l, g, [x + 10.0, y + 10.0, h - 20.0, h - 20.0], one);
    let mut left = x + h + 8.0;
    if one.unlocked.is_none() {
        l.image(g, [x + h, y + h / 2.0 - 14.0, 28.0, 28.0], "icon:lock".into());
        left += 36.0;
    }
    let ((name, about), (players, more)) = (words(one), facts(one));
    let room = x + w - 260.0 - left;
    l.raw(g, &name, 24.0, 600, WHITE, left, y + 14.0, Align::Left, room, 1);
    l.raw(g, &about, 17.0, 400, WHITE, left, y + 52.0, Align::Left, room, 2);
    let mut right = x + w - 246.0;
    if let Some(grade) = one.grade {
        cup(l, g, [x + w - 42.0, y + 17.0, 26.0, 26.0], grade);
        right -= 34.0;
    }
    l.raw(g, &players, 20.0, 600, WHITE, right, y + 18.0, Align::Right, 230.0, 1);
    l.raw(g, &more, 17.0, 400, WHITE, x + w - 246.0, y + 52.0, Align::Right, 230.0, 1);
}

fn all_achievements(l: &mut Layer, s: &State, v: &List, g: &Group, now: f64) {
    let a = &s.achievements;
    l.text(g, "achievements", 44.0, 300, WHITE, LIST_X, 40.0, Align::Left, 500.0, 1);
    // The games are there at once, and how far along they are follows.
    if a.all_stage() != Asked::Busy && waiting(l, g, a.all_stage()) {
        return;
    }
    let games = s.achievement_games();
    if games.is_empty() {
        l.text(g, "None of your games has achievements.", 22.0, 400, WHITE, LIST_X, 200.0, Align::Left, 1110.0, 1);
        return hints(l, g, PAGE, &[("B", "Back")]);
    }
    l.text(g, "all games", 20.0, 600, grey(1.0, 0.85), LIST_X, 106.0, Align::Left, 780.0, 1);
    let known = games.iter().filter_map(|(app, _)| *a.games.get(app)?);
    let sum = known.fold((0, 0), |n, p| (n.0 + p.0, n.1 + p.1));
    if sum.1 > 0 {
        progress(l, s, g, [LIST_X + LIST_W - 300.0, 104.0, 300.0], sum, false);
    }
    let up = v.scroll.at(now);
    let rows = crate::achievements::ROWS;
    let clip = &Group { clip: g.rect([0.0, LIST_Y - 4.0, 1280.0, ACH_ROW * rows as f64]), ..*g };
    for (i, (app, game)) in games.iter().enumerate().skip(up as usize).take(rows + 1) {
        let r = achievement_rect(i, up);
        let [x, y, w, h] = r;
        let on = i == v.sel;
        panel(l, s, clip, r, on, 0.46);
        let pic = [x + 6.0, y + 6.0, 107.0, h - 12.0];
        match game.wide.as_ref().or(game.cover.as_ref()) {
            Some(p) => l.photo(clip, pic, file(p), 0.0),
            None => {
                let (a, b) = item_colours(s, game, false);
                l.slab(clip, pic, a, b, 0.0);
                l.image(clip, [pic[0] + 38.0, pic[1] + 10.0, 30.0, 30.0], "icon:disc".into());
            }
        }
        l.raw(clip, &game.title, 20.0, 600, WHITE, x + 128.0, y + 18.0, Align::Left, w - 460.0, 1);
        if let Some(Some(p)) = a.games.get(app) {
            progress(l, s, clip, [x + w - 316.0, y + 10.0, 300.0], *p, on);
        }
    }
    let all = [("A", "Open"), ("B", "Back"), ("X", "Add Steam games")];
    hints(l, g, PAGE, &all[..if a.without_steam() { 3 } else { 2 }]);
}

/// Width of the square of a gamer picture or a folder of them, and how much is under it for a name.
fn cell_size(at: Option<usize>) -> (f64, f64) {
    let cols = crate::gamer::shape(at).0 as f64;
    ((LIST_W - (cols - 1.0) * CARD_GAP) / cols, if at.is_none() { 28.0 } else { 0.0 })
}

fn cell_rect(at: Option<usize>, i: usize, up: f64) -> [f64; 4] {
    let ((k, under), cols) = (cell_size(at), crate::gamer::shape(at).0);
    [LIST_X + (i % cols) as f64 * (k + CARD_GAP), LIST_Y + ((i / cols) as f64 - up) * (k + under + CARD_GAP), k, k + under]
}

fn pictures(l: &mut Layer, s: &State, at: Option<usize>, v: &List, g: &Group, now: f64) {
    let folder = at.and_then(|n| s.gamer.folders.get(n));
    l.raw(g, &folder.map_or_else(|| tr("gamer picture"), |f| f.name.as_str().into()), 44.0, 300, WHITE, LIST_X, 40.0, Align::Left, 900.0, 1);
    let cells = s.gamer_cells(at);
    // The whole name, which may not fit under the folder itself.
    let about = match cells.get(v.sel) {
        Some(Cell::Folder(n)) => {
            let f = &s.gamer.folders[*n];
            format!("{}  \u{b7}  {}", f.name, if f.pics.len() == 1 { t!("1 picture") } else { t!("{} pictures", f.pics.len()) })
        }
        Some(Cell::Steam(_)) => t!("The picture you have on Steam"),
        Some(Cell::Custom) => t!("Any picture on this PC"),
        _ => String::new(),
    };
    l.raw(g, &about, 17.0, 400, grey(1.0, 0.8), LIST_X, 106.0, Align::Left, 700.0, 1);
    l.raw(g, &t!("{} of {}", v.sel + 1, cells.len()), 20.0, 300, WHITE, PAGE[1] - 300.0, 104.0, Align::Right, 300.0, 1);
    let ((cols, rows), (k, under)) = (crate::gamer::shape(at), cell_size(at));
    let up = v.scroll.at(now);
    let clip = &Group { clip: g.rect([0.0, LIST_Y - 6.0, 1280.0, (k + under + CARD_GAP) * rows as f64 + 2.0]), ..*g };
    for (i, c) in cells.iter().enumerate().skip(up as usize * cols).take((rows + 1) * cols) {
        let r = cell_rect(at, i, up);
        let [x, y, w, h] = r;
        let on = i == v.sel;
        if on {
            l.fill(clip, [x - 4.0, y - 4.0, w + 8.0, h + 8.0], WHITE);
            l.fill(clip, r, accent(s));
        } else {
            panel(l, s, clip, r, false, 0.38);
        }
        let mut show = |r: [f64; 4], p: Option<String>| match p {
            Some(p) => l.image(clip, r, p),
            // On its way, or not to be had.
            None => l.tinted(clip, [r[0] + r[2] * 0.25, r[1] + r[2] * 0.25, r[2] * 0.5, r[2] * 0.5], "icon:person".into(), grey(1.0, 0.35)),
        };
        let icon = [x + k * 0.27, y + k * 0.27, k * 0.46, k * 0.46];
        let name: std::borrow::Cow<str> = match c {
            Cell::Picture(p) => {
                show([x, y, k, k], s.gamer.file(p).map(|p| file(&p)));
                "".into()
            }
            Cell::Steam(p) => {
                show([x, y, k, k], Some(file(p)));
                tr("Steam picture")
            }
            Cell::Folder(n) => {
                let f = &s.gamer.folders[*n];
                let gap = 6.0;
                // One picture alone fills the folder.
                let half = if f.pics.len() == 1 { k - 2.0 * gap } else { (k - 3.0 * gap) / 2.0 };
                for (i, p) in f.pics.iter().take(crate::gamer::ON_FOLDER).enumerate() {
                    let r = [x + gap + (i % 2) as f64 * (half + gap), y + gap + (i / 2) as f64 * (half + gap), half, half];
                    show(r, s.gamer.file(p).map(|p| file(&p)));
                }
                f.name.as_str().into()
            }
            Cell::Custom => {
                l.image(clip, icon, "icon:plus".into());
                tr("Custom image")
            }
        };
        if under > 0.0 {
            l.raw(clip, &name, 16.0, 600, WHITE, x + 6.0, y + k + 2.0, Align::Centre, w - 12.0, 1);
        } else if *c == Cell::Custom {
            l.raw(clip, &name, 16.0, 600, WHITE, x + 2.0, y + k - 26.0, Align::Centre, w - 4.0, 1);
        }
    }
    let what = match cells.get(v.sel) {
        Some(Cell::Folder(_)) => "Open",
        Some(Cell::Custom) => "Browse",
        _ => "Use this",
    };
    let all = [("A", what), ("B", "Back"), ("RT", "Custom image")];
    hints(l, g, PAGE, &all[..if cells.len() > cols * rows && v.sel + 1 < cells.len() { 3 } else { 2 }]);
}

const HELP: [f64; 4] = [700.0, LIST_Y, PAGE[1] - 700.0, 296.0];

fn settings(l: &mut Layer, s: &State, page: Page, v: &List, pics: Pictures, g: &Group, now: f64) {
    if matches!(page, Page::XboxGame | Page::Ps2Game | Page::Ps3Game) {
        let title = match page {
            Page::Ps2Game => s.ps2_title(),
            Page::Ps3Game => s.ps3_title(),
            _ => s.xbox_title(),
        };
        l.raw(g, title, 44.0, 300, WHITE, LIST_X, 40.0, Align::Left, 1100.0, 1);
    } else {
        l.text(g, page.title(), 44.0, 300, WHITE, LIST_X, 40.0, Align::Left, 900.0, 1);
    }
    let up = v.scroll.at(now);
    let items = page.items();
    let long = ROWS as f64 * LIST_ROW;
    let clip = &g.within([LIST_X - 10.0, LIST_Y - 2.0, LOOK_W + 20.0, long]);
    for (i, item) in items.iter().enumerate().skip(up as usize).take(ROWS + 1) {
        let y = LIST_Y + (i as f64 - up) * LIST_ROW;
        let on = i == v.sel;
        panel(l, s, clip, [LIST_X, y, LOOK_W, LIST_ROW - 4.0], on, 0.42);
        let it = s.show_item(*item);
        let shown = if on && it.steps { format!("<  {}  >", it.value) } else { it.value };
        // The value needs less room than the name in most languages, so it gets what it needs.
        let wide = ((shown.chars().count() as f64 * 10.4 + 26.0) * s.settings.text_size as f64 / 100.0).min(LOOK_W * 0.56);
        l.text(clip, it.label, 20.0, 400, WHITE, LIST_X + 18.0, y + 10.0, Align::Left, LOOK_W - wide - 48.0, 1);
        l.raw(clip, &shown, 20.0, 600, WHITE, LIST_X + LOOK_W - wide - 18.0, y + 10.0, Align::Right, wide, 1);
    }
    if items.len() > ROWS {
        // How much of a long list is in view.
        let n = items.len() as f64;
        l.fill(g, [LIST_X + LOOK_W + 10.0, LIST_Y, 3.0, long - 4.0], grey(1.0, 0.18));
        l.fill(g, [LIST_X + LOOK_W + 10.0, LIST_Y + (long - 4.0) * up / n, 3.0, (long - 4.0) * ROWS as f64 / n], grey(1.0, 0.85));
    }
    let on = items[v.sel.min(items.len() - 1)];
    if page == Page::Personalise {
        preview(l, s, on, pics, g);
    } else {
        let it = s.show_item(on);
        let [x, y, w, h] = HELP;
        panel(l, s, g, HELP, false, 0.42);
        let k = if page == Page::Profile { 128.0 } else { 84.0 };
        let art = [x + 32.0, y + 32.0, k, k];
        if page == Page::Profile {
            gamer(l, s, g, art, pics("gamer"));
            l.raw(g, &s.gamertag(), 28.0, 300, WHITE, x + 32.0 + k + 24.0, y + 58.0, Align::Left, w - k - 80.0, 1);
            let from = match &s.profile {
                _ if !s.settings.gamertag.is_empty() => "The name you typed here",
                Some(p) if !p.name.is_empty() => "Your name on Steam",
                _ => "Your name in Windows",
            };
            l.text(g, from, 17.0, 400, grey(1.0, 0.75), x + 32.0 + k + 24.0, y + 98.0, Align::Left, w - k - 80.0, 1);
        } else {
            l.image(g, art, format!("icon:{}", it.icon));
        }
        l.text(g, it.help, 20.0, 400, WHITE, x + 32.0, y + 32.0 + k + 26.0, Align::Left, w - 64.0, ((h - k - 80.0) / 25.0) as usize);
    }
    hints(l, g, PAGE, &[("A", if s.show_item(on).steps { "Change" } else { "Select" }), ("B", "Back")]);
}

/// The dashboard, small, so every change shows at once.
fn preview(l: &mut Layer, s: &State, on: Item, pics: Pictures, g: &Group) {
    let (x, y, k) = (700.0, 176.0, 0.57);
    let small = Group { s: g.s * k, clip: g.rect([x, 100.0, 520.0, 560.0]), ..g.moved(x - 214.0 * k, y - 31.0 * k) };
    if on == Item::GuideColours {
        return sample(l, s, g, [780.0, 190.0, 340.0, 0.0]);
    }
    if let Some(t) = s.layout.tabs.iter().find(|t| t.key == "home") {
        // One of them is selected, when that is what it is about.
        let n = t.tiles.iter().position(|t| t.id == "home.feature").filter(|_| matches!(on, Item::Selected | Item::Names));
        t.tiles.iter().enumerate().filter(|(i, _)| Some(*i) != n).for_each(|(_, t)| tile(l, s, pics, t, &small, 0.0));
        if let Some(n) = n {
            tile(l, s, pics, &t.tiles[n], &small, 1.0);
        }
    }
    if let Some(t) = s.layout.tabs.iter().find(|t| t.key == "media") {
        // Right under the other one, which is as high.
        let small = small.moved(0.0, 417.0);
        t.tiles.iter().filter(|t| t.rect[1] + t.rect[3] < 430.0).for_each(|t| tile(l, s, pics, t, &small, 0.0));
    }
    // Swatches of the colours on offer, in two rows.
    let spot = |i: usize, n: usize| {
        let step = (516.0 / n.div_ceil(2) as f64).min(34.0);
        [x + (i % n.div_ceil(2)) as f64 * step, 104.0 + (i / n.div_ceil(2)) as f64 * 34.0, step - 6.0, 28.0]
    };
    let around = |[x, y, w, h]: [f64; 4]| [x - 3.0, y - 3.0, w + 6.0, h + 6.0];
    if on == Item::Background {
        for (i, (name, c)) in THEMES.iter().enumerate() {
            let r = spot(i, THEMES.len());
            if s.settings.background.eq_ignore_ascii_case(name) {
                l.fill(g, around(r), WHITE);
            }
            l.grad(g, r, rgb(c[0], 0), rgb(c[2], 0), [0.0, 1.0]);
        }
    }
    if on == Item::Accent {
        for (i, (_, c)) in ACCENTS.iter().enumerate() {
            let r = spot(i, ACCENTS.len());
            if *c == s.settings.accent {
                l.fill(g, around(r), WHITE);
            }
            l.fill(g, r, rgb(*c, 0));
        }
    }
}

const PERSON: (f64, f64) = (180.0, 220.0);

fn person_rect(i: usize) -> [f64; 4] {
    let (w, h) = PERSON;
    [LIST_X + (i % CARDS.0) as f64 * (w + CARD_GAP), LIST_Y + (i / CARDS.0) as f64 * (h + CARD_GAP), w, h]
}

/// Steam's mark in the bottom right corner of the card of the Steam account.
fn steam_mark(l: &mut Layer, g: &Group, [x, y, w, h]: [f64; 4]) {
    l.image(g, [x + w - 34.0, y + h - 34.0, 26.0, 26.0], "logo:steam".into());
}

/// The very first start: who is signing in.
fn welcome(l: &mut Layer, s: &State, v: &List, g: &Group) {
    l.text(g, "who's signing in?", 44.0, 300, WHITE, LIST_X, 40.0, Align::Left, 900.0, 1);
    l.text(g, "Choose how to start. You can change this later under Settings > Profile.", 17.0, 400, grey(1.0, 0.8), LIST_X, 106.0, Align::Left, 1100.0, 1);
    for (i, c) in s.welcome_choices().into_iter().enumerate() {
        let r = person_rect(i);
        let [x, y, w, h] = r;
        panel(l, s, g, r, i == v.sel, 0.38);
        let k = 128.0;
        let art = [x + (w - k) / 2.0, y + 20.0, k, k];
        let steam = s.steam_now.and_then(|id| s.account(id)).map(|a| &a.profile);
        let (name, what) = match c {
            Welcome::Steam => {
                gamer(l, s, g, art, steam.and_then(|p| p.picture.as_ref()).map(|p| file(p)));
                steam_mark(l, g, r);
                (steam.map_or(String::new(), |p| p.name.clone()), "Steam profile")
            }
            Welcome::Default => {
                gamer(l, s, g, art, None);
                (crate::platform::user_name(), "Default profile")
            }
            Welcome::Create => {
                l.image(g, [art[0] + 32.0, art[1] + 32.0, 64.0, 64.0], "icon:plus".into());
                l.text(g, "Create a profile", 18.0, 600, WHITE, x + 8.0, y + h - 60.0, Align::Centre, w - 16.0, 1);
                continue;
            }
        };
        l.raw(g, &name, 18.0, 600, WHITE, x + 8.0, y + h - 60.0, Align::Centre, w - 16.0, 1);
        l.text(g, what, 16.0, 400, grey(1.0, 0.85), x + 8.0, y + h - 34.0, Align::Centre, w - 16.0, 1);
    }
    hints(l, g, PAGE, &[("A", "Choose"), ("B", "Skip")]);
}

fn people(l: &mut Layer, s: &State, v: &List, pics: Pictures, g: &Group) {
    if s.welcome {
        return welcome(l, s, v, g);
    }
    l.text(g, "who is playing?", 44.0, 300, WHITE, LIST_X, 40.0, Align::Left, 900.0, 1);
    l.text(g, "Everyone has pins, a history, a theme and a picture of their own.", 17.0, 400, grey(1.0, 0.8), LIST_X, 106.0, Align::Left, 1100.0, 1);
    let list = &s.people.list;
    for i in 0..(list.len() + 1).min(MOST) {
        let r = person_rect(i);
        let [x, y, w, h] = r;
        let on = i == v.sel;
        panel(l, s, g, r, on, 0.38);
        let k = 128.0;
        let art = [x + (w - k) / 2.0, y + 20.0, k, k];
        let Some(p) = list.get(i) else {
            l.image(g, [art[0] + 32.0, art[1] + 32.0, 64.0, 64.0], "icon:plus".into());
            l.text(g, "Add a profile", 18.0, 600, WHITE, x + 8.0, y + h - 60.0, Align::Centre, w - 16.0, 1);
            continue;
        };
        let current = p.id == s.people.current;
        let picture = if current { pics("gamer") } else { p.picture.as_ref().map(|p| file(p)) };
        gamer(l, s, g, art, picture);
        if p.linked().is_some() {
            steam_mark(l, g, r);
        }
        l.raw(g, &s.person_name(i), 18.0, 600, WHITE, x + 8.0, y + h - 60.0, Align::Centre, w - 16.0, 1);
        if let Some(n) = s.pad_of(&p.id) {
            l.raw(g, &t!("Controller {}", n), 16.0, 400, grey(1.0, 0.85), x + 8.0, y + h - 34.0, Align::Centre, w - 16.0, 1);
        } else if current && !s.signed_out {
            l.text(g, "Playing now", 16.0, 400, grey(1.0, 0.85), x + 8.0, y + h - 34.0, Align::Centre, w - 16.0, 1);
        }
    }
    let all = [("A", if v.sel < list.len() { "Choose" } else { "Add" }), ("B", "Back"), ("X", "Remove")];
    hints(l, g, PAGE, &all[..if list.get(v.sel).is_some_and(|p| !p.id.is_empty()) { 3 } else { 2 }]);
}

/// What fills the screen while a game or app starts.
pub fn starting(l: &mut Layer, s: &State, pics: Pictures, now: f64) {
    let Some(st) = &s.live.starting else { return };
    let gone = st.leaving.map_or(0.0, |t| Ease::CubicOut.at((now - t) / STARTING_OUT));
    let e = Ease::CubicOut.at((now - st.opened) / STARTING_IN);
    let still = &Group { x: 0.0, y: 0.0, s: 1.0, a: e * (1.0 - gone), clip: HUGE };
    l.fill(still, HUGE, [0.0, 0.0, 0.0, 1.0]);
    let found = s.find(&st.target);
    let item = found.map(|r| s.item(r));
    let plain = s.settings.high_contrast;
    if !plain {
        let (a, b) = item.map_or((rgb(s.settings.accent, 20), rgb(s.settings.accent, -30)), |i| item_colours(s, i, st.app));
        // Apps have a colour of their own to fill the screen with. For games it is only a glow behind the cover.
        let k = if st.app { 1.0 } else { 0.42 };
        let dim = |c: Rgba| [c[0] * k, c[1] * k, c[2] * k, 1.0];
        l.grad(still, s.window, dim(a), dim(b), [0.4, 1.0]);
        if let Some(p) = item.and_then(|i| i.hero.as_ref().or(i.wide.as_ref())).filter(|_| !st.app) {
            l.image(still, s.window, file(p));
            l.fill(still, s.window, [0.0, 0.0, 0.0, 0.5]);
        }
        let [x, y, w, h] = s.window;
        l.grad(still, [x, y + h * 0.45, w, h * 0.55], [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, if st.app { 0.55 } else { 0.8 }], [0.0, 1.0]);
    }
    let g = &still.zoomed(0.95 + 0.05 * e + 0.03 * gone, 640.0, 330.0);
    match (item, found) {
        (Some(i), _) if i.cover.is_some() => {
            let art = [525.0, 112.0, 230.0, 311.0];
            l.shadow(g, [art[0] + 8.0, art[1] + 10.0, art[2], art[3]], 28.0, 0.7);
            let round = if plain { 0.0 } else { s.settings.corners.radius() * 0.6 };
            l.photo(g, art, file(i.cover.as_ref().unwrap()), round);
        }
        (i, _) => {
            let k = 176.0;
            let icon = i.and_then(|i| i.icon.as_ref()).map_or(if st.app { "icon:grid" } else { "icon:pad" }.into(), |p| file(p));
            l.image(g, [640.0 - k / 2.0, 200.0, k, k], icon);
        }
    }
    l.raw(g, &st.title, 40.0, 300, WHITE, 140.0, 446.0, Align::Centre, 1000.0, 1);
    let long = now > st.opened + HINT;
    let line = if long { "This is taking a while. B goes back to the dashboard, and it opens all the same." } else { "Starting" };
    if let Some((text, parts)) = s.ps3_progress(&st.target) {
        l.raw(g, &text, 20.0, 400, grey(1.0, 0.8), 140.0, 504.0, Align::Centre, 1000.0, 1);
        l.raw(g, &parts, 17.0, 400, grey(1.0, 0.6), 140.0, 616.0, Align::Centre, 1000.0, 1);
    } else {
        l.text(g, line, 20.0, 400, grey(1.0, 0.8), 140.0, 504.0, Align::Centre, 1000.0, 1);
    }
    if s.settings.motion != Motion::Off {
        // A ring of dots, with a light that runs around it.
        const DOTS: usize = 12;
        for i in 0..DOTS {
            let turn = i as f64 / DOTS as f64;
            let (sin, cos) = (turn * std::f64::consts::TAU).sin_cos();
            let behind = ((now - st.opened) * 0.85 - turn).rem_euclid(1.0);
            let light = (1.0 - behind * 1.4).max(0.0).powi(2);
            let (x, y, d) = (640.0 + sin * 21.0, 574.0 - cos * 21.0, 5.0 + light);
            l.round(g, [x - d / 2.0, y - d / 2.0, d, d], grey(1.0, (0.16 + 0.84 * light) as f32), d / 2.0);
        }
    }
    hints(l, still, PAGE, &[("B", "Back")]);
    let _ = pics;
}

fn ask_rects(n: usize) -> ([f64; 4], f64) {
    let h = 150.0 + n as f64 * ASK_ROW + 20.0;
    let y = (720.0 - h) / 2.0;
    ([(1280.0 - ASK_W) / 2.0, y, ASK_W, h], y + 150.0)
}

pub fn question(l: &mut Layer, s: &State, now: f64) {
    let Some(q) = &s.question else { return };
    let e = Ease::CubicOut.at((now - q.opened) / 0.16);
    let full = Group { x: 0.0, y: 0.0, s: 1.0, a: e, clip: HUGE };
    l.fill(&full, HUGE, [0.0, 0.0, 0.0, 0.62]);
    let g = &full.zoomed(0.94 + 0.06 * e, 640.0, 360.0);
    let (r, rows) = ask_rects(q.answers.len());
    let [x, y, w, _] = r;
    l.shadow(g, [x + 8.0, y + 8.0, r[2], r[3]], 24.0, 0.6);
    l.fill(g, r, hex(0xE9EEEE));
    l.fill(g, [x, y, w, 5.0], accent(s));
    l.raw(g, &q.title, 27.0, 300, hex(0x222527), x + 28.0, y + 24.0, Align::Left, w - 56.0, 1);
    l.raw(g, &q.text, 17.0, 400, hex(0x454B4E), x + 28.0, y + 70.0, Align::Left, w - 56.0, 3);
    for (i, a) in q.answers.iter().enumerate() {
        let on = i == q.sel;
        let r = [x + 28.0, rows + i as f64 * ASK_ROW, w - 56.0, ASK_ROW - 6.0];
        l.fill(g, r, if on { accent(s) } else { hex(0xD3DADD) });
        l.raw(g, &s.answer_label(a), 18.0, 600, if on { WHITE } else { hex(0x333638) }, r[0] + 16.0, r[1] + 7.0, Align::Left, r[2] - 32.0, 1);
    }
}

pub fn question_hit(s: &State, x: f64, y: f64) -> Option<Hit> {
    let n = s.question.as_ref()?.answers.len();
    let (r, rows) = ask_rects(n);
    let i = (y - rows) / ASK_ROW;
    (x >= r[0] + 28.0 && x < r[0] + r[2] - 28.0 && i >= 0.0 && i < n as f64).then_some(Hit::Row(i as usize))
}

/// A name being typed, above the keyboard.
pub fn entry(l: &mut Layer, s: &State, now: f64) {
    let Some(e) = &s.entry else { return };
    let a = s.osk.as_ref().map_or(1.0, |o| Ease::CubicOut.at((now - o.opened) / 0.16));
    let g = &Group { x: 0.0, y: 0.0, s: 1.0, a, clip: HUGE };
    l.fill(g, HUGE, [0.0, 0.0, 0.0, 0.7]);
    let title = match e.what {
        EntryFor::Rename { .. } => "new name",
        EntryFor::Gamertag => "gamertag",
        EntryFor::Accent => "tile colour, such as #1080FF",
        EntryFor::Background => "background colour, such as #1080FF",
        EntryFor::Theme => "name of the theme",
        EntryFor::Person | EntryFor::Player => "name of the new profile",
        EntryFor::Find(_) => "search",
        EntryFor::XboxName => "gamertag in xbox 360 games",
    };
    let (x, w) = (KEYS[0], KEYS[1] - KEYS[0]);
    l.text(g, title, 40.0, 300, WHITE, x, 236.0, Align::Left, w, 1);
    l.fill(g, [x, 306.0, w, 56.0], WHITE);
    l.fill(g, [x + 2.0, 308.0, w - 4.0, 52.0], [0.07, 0.08, 0.08, 1.0]);
    // Keep the end of a long name in view.
    let shown: String = e.text.chars().skip(e.text.chars().count().saturating_sub(60)).collect();
    l.raw(g, &format!("{shown}|"), 24.0, 400, WHITE, x + 17.0, 317.0, Align::Left, w - 30.0, 1);
    if let (EntryFor::Accent | EntryFor::Background, Some(c)) = (&e.what, looks::from_hex(&e.text)) {
        l.fill(g, [KEYS[1] - 65.0, 312.0, 59.0, 44.0], rgb(c, 0));
    }
}

/// What the pointer is over on the screen in front.
pub fn hit(s: &State, screen: &Screen, x: f64, y: f64, now: f64) -> Option<Hit> {
    let inside = |r: [f64; 4]| x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3];
    let row = |v: &List, w: f64, n: usize| {
        let i = (y - LIST_Y) / LIST_ROW;
        (x >= LIST_X && x < LIST_X + w && i >= 0.0 && i < ROWS as f64).then_some((i + v.scroll.at(now)) as usize).filter(|&i| i < n).map(Hit::Row)
    };
    match screen {
        Screen::Shelf(v) => {
            if let Some(m) = &v.menu {
                let ([l, _, w, _], _) = drop_rect(m.of);
                let w = w.max(MENU_W);
                let i = (y - DROP_Y - DROP_H - 2.0) / MENU_ROW;
                let n = s.menu_rows(v.which, m.of).len();
                return (x >= l && x < l + w && i >= 0.0 && i < MENU_ROWS as f64).then_some(i as usize + m.top).filter(|&i| i < n).map(Hit::MenuRow);
            }
            if let Some(i) = v.drops().iter().position(|&d| inside(drop_rect(d).0)) {
                return Some(Hit::Drop(i));
            }
            if v.grid && !(v.place(0)[1]..v.place(0)[1] + GRID_H).contains(&y) {
                return None;
            }
            let at = v.scroll.at(now);
            let (from, to) = if v.grid { (0.0, GRID_H) } else { (s.window[0] - STRIP_X, s.window[0] + s.window[2] - STRIP_X) };
            v.between(at + from, at + to).find(|&i| inside(v.at(i, now))).map(Hit::Cover)
        }
        Screen::Details(d) => (0..s.details_rows(d).len()).find(|&i| inside(detail_rect(i))).map(Hit::Row),
        Screen::Chooser(p, v) => row(v, LIST_W, s.choices(p).len()),
        Screen::Achievements(v) if s.settings.achievements_grid => {
            let seen = y >= LIST_Y && y < LIST_Y + GRID.1 as f64 * GRID_STEP;
            (0..s.achievements.list.len()).find(|&i| inside(cell(i, v.scroll.at(now)))).filter(|_| seen).map(Hit::Row)
        }
        Screen::Achievements(v) => (0..s.achievements.list.len()).find(|&i| inside(achievement_rect(i, v.scroll.at(now)))).filter(|_| y >= LIST_Y).map(Hit::Row),
        Screen::AllAchievements(_) if s.achievements.all_stage() == crate::achievements::Stage::NoKey => None,
        Screen::AllAchievements(v) => (0..s.achievement_games().len()).find(|&i| inside(achievement_rect(i, v.scroll.at(now)))).filter(|_| y >= LIST_Y).map(Hit::Row),
        Screen::Settings(p, v) => row(v, LOOK_W, p.items().len()),
        Screen::Gamer(at, v) => (0..s.gamer_cells(*at).len()).find(|&i| inside(cell_rect(*at, i, v.scroll.at(now)))).filter(|_| y >= LIST_Y).map(Hit::Row),
        Screen::People(_) => (0..s.people_cards()).find(|&i| inside(person_rect(i))).map(Hit::Row),
        Screen::Friends(v) => (0..s.friends.online.len()).find(|&i| inside(card_rect(i, v.scroll.at(now)))).filter(|_| y >= LIST_Y).map(Hit::Row),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_how_long_ago_in_words() {
        let day = 86_400;
        assert_eq!([ago(0, 60), ago(0, 3600), ago(0, 3 * day), ago(0, 70 * day), ago(0, 800 * day)], ["just now", "1 hour ago", "3 days ago", "2 months ago", "2 years ago"]);
    }
}
