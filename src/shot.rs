//! Development helpers: draw a scripted scene to a PNG, or time frames, without a window.
//!   rx360 --shot out.png "search left a" [ms after the last press] [demo games] [WxH] [picture folder]
//!   rx360 --bench
use crate::{
    friends::{Friend, Reply},
    images::Loader,
    library::{Game, Info, Source, unix_now},
    render::{Fit, Renderer},
    scene,
    state::{Action, Layout, Settings, State, TileStyle},
};
use std::{error::Error, sync::Arc, time::Instant};

type Res<T> = Result<T, Box<dyn Error>>;

pub type Card = (wgpu::AdapterInfo, wgpu::Device, wgpu::Queue, wgpu::Adapter);

pub fn gpu(instance: &wgpu::Instance, surface: Option<&wgpu::Surface>, backends: wgpu::Backends, screen: Option<(u32, u32)>) -> Res<Card> {
    // Best is the card the screen is plugged into.
    let same = screen.and_then(|ids| {
        let mut all = pollster::block_on(instance.enumerate_adapters(backends)).into_iter();
        all.find(|a| {
            let i = a.get_info();
            (i.vendor, i.device) == ids && surface.is_none_or(|s| a.is_surface_supported(s))
        })
    });
    let ask = instance.request_adapter(&wgpu::RequestAdapterOptions {
        // The dashboard is light work; leave the big GPU asleep until a game starts.
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: surface,
        ..Default::default()
    });
    let adapter = match same {
        Some(a) => a,
        None => pollster::block_on(ask)?,
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..Default::default()
    }))?;
    Ok((adapter.get_info(), device, queue, adapter))
}

fn demo(n: usize) -> Vec<Game> {
    const NAMES: [&str; 8] =
        ["Ember Coast", "Night Courier", "Hollow Atlas", "Paper Armada", "Quiet Orbit", "Redline Valley", "The Long Winter Below the Mountain", "Tiny Harvest"];
    (0..n)
        .map(|i| Game {
            title: if i < 8 { NAMES[i].into() } else { format!("{} {}", NAMES[i % 8], i / 8 + 1) },
            target: format!("steam://rungameid/{i}"),
            last_played: unix_now() - 86_400 * i as u64,
            source: Source::Steam,
            place: Some("/".into()),
            info: Some(Arc::new(Info {
                genres: [["Racing", "Open World"], ["Adventure", "Stealth"], ["Puzzle", "Casual"], ["Strategy", "Simulation"]][i % 4].map(String::from).to_vec(),
                by: "Demo Studio".into(),
                year: Some(2015 + i as i64 % 10),
                about: "A made-up game that shows how a real one would look here, with a few lines about what it is and why anyone would want to play it.".into(),
            })),
            ..Default::default()
        })
        .collect()
}

fn demo_apps() -> Vec<Game> {
    ["Calculator", "Discord", "Firefox", "Notepad", "Paint", "Spotify", "VLC media player"]
        .iter()
        .enumerate()
        .map(|(i, n)| Game {
            title: n.to_string(),
            target: format!(r"shell:AppsFolder\{n}"),
            source: if i % 3 == 0 { Source::Store } else { Source::Desktop },
            icon: crate::brands::brand(&n.to_lowercase()).map(|_| format!("logo:{}", n.to_lowercase()).into()),
            last_played: if i % 2 == 1 { unix_now() - 40_000 * (i as u64 + 1) } else { 0 },
            ..Default::default()
        })
        .collect()
}

fn demo_friends() -> Reply {
    let all = [("Mara", Some("Ember Coast")), ("Tobi_K", Some("Quiet Orbit")), ("quietstorm", None), ("Ola", None), ("BeepBoop", None), ("Nia", None), ("zed", None)];
    let one = |(i, (n, g)): (usize, &(&str, Option<&str>))| Friend {
        id: i.to_string(),
        name: n.to_string(),
        game: g.map(String::from),
        join: g.map(|_| String::new()),
        status: if i > 4 { "Away" } else { "Online" },
        ..Default::default()
    };
    Reply::Online { friends: all.iter().enumerate().map(one).collect(), total: 41 }
}

pub fn run(args: &[String]) -> Res<()> {
    let arg = |i: usize| args.get(i).map(String::as_str);
    let bench = args[0] == "--bench";
    let (w, h) = arg(5).and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).unwrap_or((1920u32, 1080u32));
    let (info, device, queue, _) = gpu(&wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle()), None, wgpu::Backends::all(), None)?;
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut r = Renderer::new(device, queue, format, Loader::new(|| {}), crate::render::read_fonts(), Default::default());
    let tex = r.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = tex.create_view(&Default::default());
    let mut s = State::new(Layout::built_in(), Settings { gamertag: "Player One".into(), ..Default::default() }, 0.0);
    s.clock = "8:45 PM".into();
    s.window = Fit::new(w, h).window();
    s.set_apps(demo_apps());
    s.set_games(demo(arg(4).and_then(|n| n.parse().ok()).unwrap_or(if bench { 500 } else { 24 })));
    let pictures = arg(6).map(|d| crate::find_pictures(d.as_ref())).unwrap_or_default();
    let pics = |id: &str| pictures.get(id).cloned();
    let settle = |r: &mut Renderer, s: &State, t: f64| {
        loop {
            r.receive();
            let over = s.guide.as_ref().is_some_and(|g| g.over_game);
            let layers = if over { scene::build_overlay(s, &pics, t) } else { scene::build(s, &pics, t) };
            r.draw(&layers, w, h, &view, wgpu::Color::TRANSPARENT);
            if !r.loading() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };

    if bench {
        // Every moving scene at a chosen frame rate. "First" is a cold start, "again" is the same thing repeated.
        let hz: f64 = arg(1).and_then(|h| h.parse().ok()).unwrap_or(540.0);
        println!("{} ({:?}), {w}x{h}, 500 games, {hz} Hz = {:.2} ms per frame", info.name, info.backend, 1000.0 / hz);
        settle(&mut r, &s, 5.0);
        let start = Instant::now();
        for l in scene::upcoming(&s, &pics) {
            r.warm(&l, w, h);
        }
        println!("preparing ahead took {:.1} ms", start.elapsed().as_secs_f64() * 1000.0);
        r.cpu_only = true;
        let mut t = 10.0;
        for round in ["first", "again", "glass"] {
            for (name, script) in [
                ("tab slide", vec![Action::NextTab; 7]),
                ("focus move", vec![Action::Left, Action::Up, Action::Right, Action::Down, Action::Left]),
                ("My Games", vec![Action::Right; 12]),
                ("guide", vec![Action::Guide, Action::Down, Action::Right, Action::Guide]),
            ] {
                let tile_style = if round == "glass" { TileStyle::Glass } else { TileStyle::Gradient };
                s = State::new(Layout::built_in(), Settings { tile_style, ..Default::default() }, 0.0);
                s.window = Fit::new(w, h).window();
                s.set_games(demo(500));
                if name == "focus move" {
                    s.tab = s.layout.tabs.len() - 1;
                }
                if name == "My Games" {
                    s.input(Action::Search, t);
                    t += 5.0;
                }
                let mut ms = vec![];
                for a in script {
                    if a == Action::Guide { s.guide_press(false, t) } else { s.input(a, t) }
                    for _ in 0..(hz * 0.45) as usize {
                        t += 1.0 / hz;
                        let start = Instant::now();
                        s.tick(t);
                        r.receive();
                        r.draw(&scene::build(&s, &|_| None, t), w, h, &view, wgpu::Color::BLACK);
                        ms.push(start.elapsed().as_secs_f64() * 1000.0);
                        r.device.poll(wgpu::PollType::wait_indefinitely())?;
                    }
                }
                let late = ms.iter().filter(|m| **m > 1000.0 / hz).count();
                ms.sort_by(f64::total_cmp);
                let at = |q: f64| ms[((ms.len() - 1) as f64 * q) as usize];
                println!("{name:11} {round}: median {:.2}  99% {:.2}  worst {:.2} ms, over budget {late} of {}", at(0.5), at(0.99), at(1.0), ms.len());
            }
        }
        return Ok(());
    }

    let mut t = 5.0;
    for word in arg(2).unwrap_or("").split_whitespace() {
        t += 5.0;
        s.tick(t);
        let a = match word {
            "left" => Action::Left,
            "right" => Action::Right,
            "up" => Action::Up,
            "down" => Action::Down,
            "a" => Action::Activate,
            "b" => Action::Back,
            "y" => Action::Search,
            "lb" => Action::PrevTab,
            "rb" => Action::NextTab,
            "x" => Action::Details,
            "start" => Action::Options,
            "lt" => Action::JumpBack,
            "rt" => Action::JumpNext,
            "ls" => Action::Caps,
            "rs" => Action::Symbols,
            "friends" => {
                s.settings.steam_key = "0".repeat(32);
                s.friends_reply(demo_friends(), t);
                continue;
            }
            "all" => {
                s.settings.steam_key = "0".repeat(32);
                s.open_all_achievements(t);
                let apps: Vec<_> = s.achievement_games().iter().map(|g| g.0).collect();
                apps.into_iter().enumerate().for_each(|(i, a)| s.achievements_reply(crate::achievements::Reply::Progress(a, Some(([23, 51, 4, 0, 37, 12][i % 6], [51, 51, 40, 63, 49, 100][i % 6]))), t));
                s.achievements_reply(crate::achievements::Reply::AllGames(None), t);
                continue;
            }
            // A game's achievements, with made-up ones.
            "achievements" => {
                use crate::achievements::{Achievement, Of, Reply};
                let names = ["First Light", "Cartographer", "Untouched", "Night Shift", "The Long Way", "Collector", "Whisper", "Last Ember"];
                let one = |(i, n): (usize, &&str)| Achievement { id: n.to_string(), picture: n.to_string(), name: n.to_string(), about: "Do something worth remembering.".into(), secret: i % 8 == 6, players: Some([739, 410, 64, 585, 312, 187, 92, 13][i % 8]), unlocked: (i < 13).then(|| crate::library::unix_now() - 90_000 * (i as u64 + 1)), ..Default::default() };
                s.settings.steam_key = "0".repeat(32);
                s.open_achievements(Of::Steam(620), "Ember Coast".into(), t);
                s.achievements_reply(Reply::List { of: Of::Steam(620), list: (0..46).map(|i| (i, &names[i % 8])).map(one).collect() }, t);
                // Pictures, from the picture folder.
                let files = arg(6).and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.is_file());
                names.iter().zip(files).for_each(|(n, p)| s.achievements_reply(Reply::Icon(Of::Steam(620), n.to_string(), p), t));
                continue;
            }
            // The trophies of a PS3 game, with pictures from the picture folder.
            "trophies" => {
                use crate::achievements::{Achievement, Grade::*, Of, Reply};
                let all = [
                    ("Master of the Harbour", "Unlock all other trophies.", Platinum), ("Storm Chaser", "Cross the strait in the great storm.", Gold), ("Nothing Broken", "Finish a voyage without a scratch.", Silver),
                    ("First Light", "Leave the harbour for the first time.", Bronze), ("Cartographer", "Draw every island on the map.", Silver), ("Night Shift", "Sail from dusk until dawn.", Bronze),
                    ("Old Friends", "Meet the lighthouse keeper again.", Bronze), ("The Long Way", "Sail around the cape.", Gold), ("Collector", "Find 50 glass floats.", Bronze), ("Whisper", "Listen.", Silver),
                ];
                let of = Of::Ps3(*b"BLUS30001");
                let made = |(i, (n, about, g)): (usize, &(&str, &str, _))| Achievement { id: n.to_string(), picture: (i % 8).to_string(), name: n.to_string(), about: about.to_string(), secret: i == 9, grade: Some(*g), unlocked: (i < 7).then(|| unix_now() - 90_000 * i as u64 - 60), ..Default::default() };
                s.open_achievements(of, "Glass Harbour".into(), t);
                s.achievements_reply(Reply::List { of, list: all.iter().enumerate().map(made).collect() }, t);
                let files = arg(6).and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.is_file());
                let mut files: Vec<_> = files.collect();
                files.sort();
                files.into_iter().enumerate().for_each(|(i, p)| s.achievements_reply(Reply::Icon(of, i.to_string(), p), t));
                continue;
            }
            // One of them was unlocked just now: trophy:gold
            w if w.starts_with("trophy:") => {
                use crate::achievements::Grade;
                let g = Grade::ALL.into_iter().find(|g| g.name().eq_ignore_ascii_case(&w[7..])).ok_or("trophy:gold")?;
                let name = ["Master of the Harbour", "Storm Chaser", "Nothing Broken", "First Light"][Grade::ALL.iter().position(|a| *a == g).unwrap_or(0)];
                s.announce(crate::notice::Notice::trophy(Some(g), name), t);
                continue;
            }
            // How far along the achievements of each game are.
            "progress" => {
                use crate::achievements::{Of, Reply};
                (0..s.games.len() as u32).for_each(|i| s.achievements_reply(Reply::Progress(Of::Steam(i), Some((7 + i * 5 % 31, 38))), t));
                continue;
            }
            // Pin the first few games and an app.
            "pins" => {
                s.book.pins = s.games.iter().step_by(3).take(5).chain(s.apps.iter().take(1)).map(|g| g.target.clone()).collect();
                s.refresh();
                continue;
            }
            // Gamer pictures, from the picture folder.
            "faces" => {
                use crate::gamer::{Folder, Reply};
                let pic = |i: usize| format!("{}/cover{}.png", arg(6).unwrap_or("."), i % 8);
                s.profile = Some(crate::state::Profile { name: "Player One".into(), picture: Some(pic(3).into()) });
                let one = |(n, name): (usize, &str)| Folder { name: name.into(), pics: (0..9 + n * 5).map(|i| pic(i + n)).collect() };
                s.gamer_reply(Reply::Folders(["Ember Coast", "Hollow Atlas", "Mine", "Quiet Orbit"].into_iter().enumerate().map(one).collect()), t);
                continue;
            }
            // Really fetch the gamer pictures that are wanted now. Uses the network.
            "fetch" => {
                let want = s.take_effects().into_iter().filter_map(|e| if let crate::state::Effect::GamerPictures(p) = e { Some(p) } else { None }).flatten().collect();
                let got = std::sync::Mutex::new(vec![]);
                let dir = std::path::Path::new(arg(6).unwrap_or(".")).join("fetched");
                crate::art::gamer_pictures(&dir, want, |a, p| {
                    got.lock().unwrap().push((a, p));
                    true
                });
                for (a, p) in got.into_inner().unwrap() {
                    s.gamer_reply(crate::gamer::Reply::Picture(a, p), t);
                }
                continue;
            }
            // One of the services on Video or Music was used: used:media.twitch
            w if w.starts_with("used:") => {
                s.book.large.insert(w[5..].split('.').next().unwrap_or_default().into(), w[5..].into());
                s.arrange();
                continue;
            }
            // Liner is here, or on its way: liner:43. With a question mark it is asked about.
            "liner" => {
                let mut all = s.apps.clone();
                all.retain(|a| a.source != crate::library::Source::Web);
                all.push(crate::library::Game { title: crate::liner::NAME.into(), target: "Liner".into(), source: crate::library::Source::Desktop, ..Default::default() });
                s.set_apps(all);
                continue;
            }
            "liner?" => {
                s.ask_liner(t);
                continue;
            }
            w if w.starts_with("liner:") => {
                s.liner_event(w[6..].parse().map_or(crate::setup::Event::Installing, crate::setup::Event::Loading), t);
                continue;
            }
            // The same for YouTube.
            "tube?" => {
                s.ask_youtube(t);
                continue;
            }
            w if w.starts_with("tube:") => {
                s.tube_event(crate::tube::Event::Setup(w[5..].parse().map_or(crate::setup::Event::Installing, crate::setup::Event::Loading)), t);
                continue;
            }
            // YouTube is open, and was in front last.
            "youtube" => {
                s.live.open = vec![crate::play::Open { title: "YouTube".into(), target: Some(crate::state::YOUTUBE.into()), app: true, windows: vec![3], ..Default::default() }];
                s.used(3);
                continue;
            }
            // The first game of the library is open, and an app.
            "running" => {
                let open = |g: &Game, app| crate::play::Open { title: g.title.clone(), target: Some(g.target.clone()), app, windows: vec![1 + app as isize], ..Default::default() };
                let apps = s.apps.iter().filter(|a| a.title == "Spotify").map(|a| open(a, true));
                s.live.open = s.games.iter().take(1).map(|g| open(g, false)).chain(apps).collect();
                continue;
            }
            "screens" => {
                s.monitors = ["Screen 1, 2560 x 1440", "Screen 2, 1920 x 1080"].iter().enumerate().map(|(i, n)| (i.to_string(), n.to_string())).collect();
                continue;
            }
            // Three Steam accounts, of which the first is that of the player.
            "steam" => {
                let one = |(i, n): (usize, &&str)| crate::accounts::Account {
                    id: i as u64 + 1,
                    profile: crate::state::Profile { name: n.to_string(), picture: arg(6).map(|d| format!("{d}/cover{}.png", i + 2).into()) },
                };
                s.steam_found(["Player One", "Mara_K", "tobi"].iter().enumerate().map(one).collect(), Some(1));
                continue;
            }
            "new" => {
                s.named_person("Mara".into(), t);
                continue;
            }
            "others" => {
                for (i, n) in ["Mara", "Tobi"].iter().enumerate() {
                    let picture = arg(6).map(|d| format!("{d}/cover{i}.png").into());
                    s.people.list.push(crate::people::Person { id: (i + 1).to_string(), name: n.to_string(), picture, ..Default::default() });
                }
                continue;
            }
            // The Guide of the second one over the dashboard of the first.
            "visit" => {
                s.step_aside();
                s.pad_acts(2, Action::Guide, t);
                s.become_person("1".into(), Settings { gamertag: "Mara".into(), accent: crate::looks::ACCENTS[3].1, ..Default::default() }, Default::default(), t);
                s.interlude = None;
                s.guide_press(false, t);
                continue;
            }
            "seats" => {
                for (i, p) in s.people.list.clone().into_iter().take(2).enumerate() {
                    s.sit(i as u8 + 1, p.id);
                }
                continue;
            }
            // By Spotify, or by what is after it.
            w if w == "song" || w.starts_with("song:") => {
                use crate::guide::Song;
                let song = Song { title: "Harbour Lights".into(), artist: "The Demo Tapes".into(), app: w.strip_prefix("song:").unwrap_or("Spotify").into(), cover: arg(6).map(|d| format!("{d}/song.png").into()), at: 83.0, length: 214.0, playing: true };
                s.set_player(Some(song), Some((0.45, false)), t);
                continue;
            }
            // The song is paused.
            "paused" => {
                let song = s.player.song.clone().map(|p| crate::guide::Song { playing: false, ..p });
                s.set_player(song, Some((0.45, false)), t);
                continue;
            }
            "release" => {
                s.update.installed = true;
                s.update_event(crate::update::Event::Latest(Some("99.0.0".into())), true, t);
                continue;
            }
            "update" => {
                s.tube_event(crate::tube::Event::Installed(Some(("/".into(), "2.0.0".into()))), t);
                s.tube_event(crate::tube::Event::Latest("2.1.1".into()), t);
                continue;
            }
            // Xbox 360 games: a few in the library, all there is to play them, the settings for one, and a
            // question after one that did not start.
            "x360" => {
                let one = |(i, n): (usize, &str)| Game { target: format!("xenia:0000000{}", i + 1), source: Source::Xbox, last_played: unix_now() - 60 * i as u64, ..Game { title: n.into(), ..demo(1).remove(0) } };
                let all = ["Copper Moon", "Star Harbour", "The Glass Regiment"].into_iter().enumerate().map(one).collect::<Vec<_>>();
                s.set_games([all, demo(12)].concat());
                continue;
            }
            "x360-ready" => {
                use crate::xbox::{config::Known, pages::Read, profile::{Found, Xuid}, wiki, work::{Event, Id, Seen}, xenia::Here};
                let xenia = Some(Here { exe: "x".into(), storage: "x".into(), content: "x".into(), ours: true });
                let profiles = vec![Found { id: Xuid(0xE030_0000_0000_0001), gamertag: "Player One".into() }];
                s.people.list[0].xbox = Some(Id { xuid: profiles[0].id.to_string(), gamertag: "Player One".into(), country: 103, language: 1 });
                s.xbox.kept.folders = vec!["D:\\Games\\Xbox 360".into(), "E:\\Backups".into()];
                ["a1b2c3d", "9f27f98"].iter().for_each(|t| s.xbox.kept.switch(t));
                s.xbox_event(Event::Seen(Box::new(Seen { xenia, profiles, can_go_back: true })), t);
                s.xbox_event(Event::Known(Known::built_in()), t);
                let page = wiki::read("### Recommended Settings\nprotect_zero = false\n(Fixes crashes.)\ngpu = \"vulkan\"\n(Faster.)\n");
                s.xbox_event(Event::Pages([("xenia:00000001".to_string(), Read { page: page.into(), title: None, address: String::new() })].into()), t);
                continue;
            }
            "x360-settings" => {
                s.open_page(crate::settings::Page::Xbox, t);
                continue;
            }
            "x360-game" => {
                s.open_xbox_game("xenia:00000001".into(), t);
                continue;
            }
            // Who is about to play for the first time.
            "x360-new" => {
                s.people.list[0].xbox = None;
                continue;
            }
            // The first of them is being played.
            "x360-running" => {
                let (title, target) = (s.games[0].title.clone(), s.games[0].target.clone());
                s.xbox.running = Some((target.clone(), title.clone()));
                s.live.open = vec![crate::play::Open { title, target: Some(target), windows: vec![1], ..Default::default() }];
                continue;
            }
            // Ask whether to close it.
            "x360-close" => {
                if let Some(o) = s.live.open.first().cloned() {
                    s.ask_close(o, t);
                }
                continue;
            }
            "x360-broken" => {
                s.xbox.kept.every.quality = crate::xbox::config::Quality::High;
                s.xbox.running = Some(("xenia:00000001".into(), "Copper Moon".into()));
                s.xbox_event(crate::xbox::work::Event::Ended { target: "xenia:00000001".into(), code: Some(1), seconds: 4 }, t);
                continue;
            }
            // The same for PS2 games.
            "ps2" => {
                let one = |(i, n): (usize, &str)| Game { target: format!("pcsx2:SLUS-2000{}", i + 1), source: Source::Ps2, last_played: unix_now() - 60 * i as u64, ..Game { title: n.into(), ..demo(1).remove(0) } };
                let all = ["Paper Lanterns", "Iron Tide", "Last Train North"].into_iter().enumerate().map(one).collect::<Vec<_>>();
                s.set_games([all, demo(12)].concat());
                continue;
            }
            "ps2-ready" => {
                use crate::ps2::{codes, disc::Disc, library::More, pcsx2::Here, work::{Event, Seen}};
                s.ps2.kept.folders = vec!["D:\\Games\\PS2".into()];
                ["v2.6.2", "v2.6.3"].iter().for_each(|t| s.ps2.kept.switch(t));
                s.ps2_event(Event::Seen(Box::new(Seen { pcsx2: Some(Here { exe: "x".into(), ours: true }), bios: vec!['E'], can_go_back: true })), t);
                let codes = codes::read("[Widescreen 16:9]\n[60 FPS]\n[No Blur]\n[Progressive Scan]\n[Higher Detail Far Away]\n");
                s.ps2_event(Event::More([("pcsx2:SLUS-20001".to_string(), More { disc: Disc { serial: "SLUS-20001".into(), crc: 1 }, codes, runs: 5 })].into()), t);
                let own = s.ps2.kept.games.entry("pcsx2:SLUS-20001".into()).or_default();
                (own.faster, own.wide) = (Some(true), Some(true));
                own.codes.insert("No Blur".into());
                continue;
            }
            "ps2-settings" => {
                s.open_page(crate::settings::Page::Ps2, t);
                continue;
            }
            "ps2-game" => {
                s.open_ps2_game("pcsx2:SLUS-20001".into(), t);
                continue;
            }
            "ps2-codes" => {
                s.ps2.at = Some("pcsx2:SLUS-20001".into());
                s.open_chooser(crate::lists::Purpose::Ps2Codes, t);
                continue;
            }
            // The two questions there are the first time, and the one after a game that did not start.
            "ps2-get" => {
                if let Some(r) = s.find("pcsx2:SLUS-20001") {
                    s.start_ps2(r, t);
                    s.ps2_event(crate::ps2::work::Event::Own(crate::emu::own::Event::Sought(None)), t);
                }
                continue;
            }
            "ps2-bios" => {
                use crate::{emu::own, ps2::work::Event};
                s.question = None;
                s.ps2_event(Event::Own(own::Event::Ready("copy-1".into())), t);
                s.ps2_event(Event::Looked { bios: vec![], cards: 0 }, t);
                continue;
            }
            "ps2-broken" => {
                s.ps2.running = Some(("pcsx2:SLUS-20001".into(), "Paper Lanterns".into()));
                let crate::emu::cover::Say::Stop { title, text, safer } = crate::emu::cover::explain("GS", "") else { continue };
                s.ps2_event(crate::ps2::work::Event::Ended { target: "pcsx2:SLUS-20001".into(), code: Some(1), seconds: 4, why: Some(crate::ps2::work::Why { title, text, safer, runtime: false }) }, t);
                continue;
            }
            // And for PS3 games.
            "ps3" => {
                let one = |(i, n): (usize, &str)| Game { target: format!("rpcs3:BLUS3000{}", i + 1), source: Source::Ps3, last_played: unix_now() - 60 * i as u64, ..Game { title: n.into(), ..demo(1).remove(0) } };
                let all = ["Glass Harbour", "Wide Roads", "Ember Line"].into_iter().enumerate().map(one).collect::<Vec<_>>();
                s.set_games([all, demo(12)].concat());
                continue;
            }
            "ps3-ready" => {
                use crate::ps3::{codes::{Code, Codes, Hit}, disc::Disc, library::More, rpcs3::Here, work::{Event, Seen}};
                s.ps3.kept.folders = vec!["D:\\Games\\PS3".into()];
                ["0.0.43", "0.0.44"].iter().for_each(|t| s.ps3.kept.switch(t));
                s.ps3_event(Event::Seen(Box::new(Seen { rpcs3: Some(Here { exe: "x".into(), ours: true }), sony: Some("4.92".into()), can_go_back: true })), t);
                let code = |n: &str| Code { name: n.into(), hits: vec![Hit { name: n.into(), ..Default::default() }], ..Default::default() };
                let codes = Codes { all: ["60 FPS", "Disable Motion Blur", "Skip Intro Videos", "Wider Field of View"].map(code).into(), later: None };
                let more = More { disc: Disc { serial: "BLUS30001".into(), version: "01.02".into() }, codes, runs: 4, ..Default::default() };
                s.ps3_event(Event::More([("rpcs3:BLUS30001".to_string(), more)].into()), t);
                let own = s.ps3.kept.games.entry("rpcs3:BLUS30001".into()).or_default();
                own.faster = Some(true);
                own.codes.insert("Disable Motion Blur".into());
                continue;
            }
            "ps3-settings" => {
                s.open_page(crate::settings::Page::Ps3, t);
                continue;
            }
            "ps3-game" => {
                s.open_ps3_game("rpcs3:BLUS30001".into(), t);
                continue;
            }
            "ps3-codes" => {
                s.ps3.at = Some("rpcs3:BLUS30001".into());
                s.open_chooser(crate::lists::Purpose::Ps3Codes, t);
                continue;
            }
            "ps3-start" => {
                if let Some(r) = s.find("rpcs3:BLUS30001") {
                    s.launch(r, t);
                }
                continue;
            }
            "ps3-sony" => {
                (s.ps3.seen.sony, s.ps3.looked) = (None, true);
                continue;
            }
            "ps3-wait" => {
                s.answer_ps3(crate::ps3::menu::Say::Sony, t);
                continue;
            }
            "ps3-prepares" => {
                s.ps3_event(crate::ps3::work::Event::Preparing { target: "rpcs3:BLUS30001".into(), parts: 412 }, t);
                continue;
            }
            // A picture for each game, and one behind the details, from the folder.
            "art" => {
                let dir = std::path::PathBuf::from(arg(6).unwrap_or("."));
                let have = |n: String| Some(dir.join(n)).filter(|p| p.is_file());
                for i in 0..s.games.len() {
                    s.games[i].cover = have(format!("cover{}.png", i % 8));
                    s.games[i].wide = have(format!("wide{}.png", i % 8));
                    s.games[i].hero = have(format!("hero{}.png", i % 3));
                }
                continue;
            }
            // One field of the settings, as in settings.json: set:tile_style="glass"
            w if w.starts_with("set:") => {
                let (k, v) = w[4..].split_once('=').ok_or("set:name=value")?;
                let mut all = serde_json::to_value(&s.settings)?;
                all[k] = serde_json::from_str(v)?;
                let keys = (s.settings.steam_key.clone(), s.settings.steamgriddb_key.clone());
                s.settings = serde_json::from_value(all)?;
                (s.settings.steam_key, s.settings.steamgriddb_key) = keys;
                crate::lang::choose(&s.settings.language, std::path::Path::new("."));
                let at = crate::lang::Local { year: 2026, month: 12, day: 26, weekday: 6, hour: 20, minute: 45 };
                (s.clock, s.date) = (crate::lang::clock(at, s.settings.clock_24), crate::lang::date(at, s.settings.date, 1));
                continue;
            }
            // One of the themes: look:Frutiger_Aero
            w if w.starts_with("look:") => {
                let name = w[5..].replace('_', " ");
                crate::looks::built_in().iter().find(|l| l.name == name).ok_or("no such theme")?.put_on(&mut s.settings);
                continue;
            }
            // The artwork picker, with pictures from the folder in the last argument.
            "key" => {
                s.settings.steamgriddb_key = "0".repeat(32);
                continue;
            }
            "list" | "pics" => {
                use crate::picker::{Match, Pic, Reply};
                let ticket = s.last_ticket;
                let m = |id, n: &str| Match { id, name: n.into() };
                let r = if word == "list" {
                    Reply::Matches(["Ember Coast (2019)", "Ember Coast: Remastered (2024)", "Ember Coast 2 (2022)", "Embers (2020)"].iter().map(|n| m(1, n)).collect())
                } else {
                    let mut files: Vec<_> = arg(6).and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten().map(|e| e.path()).collect();
                    files.sort();
                    Reply::Pictures(
                        m(1, "Ember Coast (2019)"),
                        (0..18).map(|i| Pic { id: i as u64, url: String::new(), thumb_url: String::new(), thumb: files.get(i).cloned() }).collect(),
                    )
                };
                s.grid_reply(ticket, r, t);
                continue;
            }
            // Windows shows apps in dark colours.
            "dark" => {
                s.dark = true;
                continue;
            }
            // A controller that is so full, in percent, also on a cable, or on a cable without telling: battery:45, charging:45, wired
            w if w.split(':').next().is_some_and(|k| ["battery", "charging", "wired"].contains(&k)) => {
                let (kind, percent) = w.split_once(':').unwrap_or((w, "50"));
                let n = crate::battery::step(percent.parse()?);
                s.pads = Some(crate::pad::first([Some(match kind {
                    "battery" => crate::pad::Battery::Level(n),
                    "charging" => crate::pad::Battery::Charging(n),
                    _ => crate::pad::Battery::Wired,
                })]));
                continue;
            }
            // So many controllers are connected: pads:5
            w if w.starts_with("pads:") => {
                let n: usize = w[5..].parse()?;
                s.pads = Some(std::array::from_fn(|i| (i < n).then_some(crate::pad::Battery::Level(2))));
                continue;
            }
            // Controller 6 is there: pad:6
            w if w.starts_with("pad:") => {
                let n: usize = w[4..].parse()?;
                s.announce(crate::notice::Notice::pad(n, crate::t!("Controller {} connected", n)), t);
                continue;
            }
            // Player 2 has a new achievement: unlocked:2
            w if w.starts_with("unlocked") => {
                let player = w.strip_prefix("unlocked:").map_or(Ok(1), str::parse)?;
                s.announce(crate::notice::Notice::achievement(Some(player), "The Long Way Home", Some(20)), t);
                continue;
            }
            w if w.starts_with("said") => {
                s.say(w.strip_prefix("said:").unwrap_or("Xenia is up to date").replace('_', " "), t);
                continue;
            }
            "opening" => {
                s.start_opening(t);
                continue;
            }
            "signin" => {
                s.signing_in(t);
                continue;
            }
            "exit" => {
                s.go(crate::interlude::Kind::Exiting, true, t);
                continue;
            }
            // The very first start, with a Steam account on the PC.
            "welcome" => {
                s.welcome = true;
                s.steam_found(vec![crate::accounts::Account { id: 1, profile: crate::state::Profile { name: "SteamName".into(), picture: None } }], Some(1));
                s.open_welcome(t);
                continue;
            }
            // A game asks who is playing, on a controller nobody is signed in on. The number is how many it wants.
            "ask1" | "ask4" => {
                const X: &str = "xenia:4D5307E6";
                s.xbox.running = Some((X.into(), "Halo 3".into()));
                s.live.open = vec![crate::play::Open { title: "Halo 3".into(), target: Some(X.into()), windows: vec![8], ..Default::default() }];
                // Some of them have a Steam account, and some a picture.
                for (i, name) in ["Marlowe", "Ann", "Ben", "Zoe", "tobi", "Iris", "Kai", "Noor"].into_iter().take(if word == "ask1" { 3 } else { 8 }).enumerate() {
                    let picture = arg(6).filter(|_| i % 4 != 2).map(|d| format!("{d}/cover{}.png", i % 4).into());
                    s.people.list.push(crate::people::Person { id: name.into(), name: name.into(), steam: Some((i % 3 == 0).into()), picture, ..Default::default() });
                }
                s.set_pads(crate::pad::first([Some(crate::pad::Battery::Unknown), Some(crate::pad::Battery::Unknown), None, None]), t);
                s.sit(1, "Marlowe".into());
                s.game_asks(if word == "ask1" { 1 } else { 4 }, Some(2), t);
                s.ask_for_game(Some(8), t);
                continue;
            }
            "guide" | "over" => {
                s.guide_press(word == "over", t);
                continue;
            }
            // The Guide button is held, over the dashboard or over a game.
            "hold" | "holdover" => {
                s.power_press(word == "holdover", t);
                continue;
            }
            _ => {
                word.trim_start_matches("type:").replace('_', " ").chars().for_each(|c| s.type_char(c));
                continue;
            }
        };
        s.input(a, t);
    }
    t += arg(3).and_then(|m| m.parse::<f64>().ok()).unwrap_or(1000.0) / 1000.0;
    s.tick(t);
    settle(&mut r, &s, t);

    let stride = (w * 4).next_multiple_of(256);
    let buf = r.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (stride * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = r.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: None } },
        tex.size(),
    );
    r.queue.submit([enc.finish()]);
    buf.map_async(wgpu::MapMode::Read, .., |r| r.expect("read back"));
    r.device.poll(wgpu::PollType::wait_indefinitely())?;
    let data = buf.get_mapped_range(..)?;
    let rows: Vec<u8> = data.chunks_exact(stride as usize).flat_map(|r| &r[..w as usize * 4]).copied().collect();
    image::save_buffer(arg(1).ok_or("missing output path")?, &rows, w, h, image::ExtendedColorType::Rgba8)?;
    Ok(())
}
