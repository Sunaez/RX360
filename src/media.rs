//! What is playing on this PC, in whichever app, and how loud: for the player in the Guide.
#![cfg_attr(not(windows), allow(dead_code))]
use crate::guide::{MediaKey, Song};
use std::{path::PathBuf, sync::mpsc, time::Duration};

pub enum Ask {
    Watch(Pace),
    Press(MediaKey),
}

/// How often to look.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Pace {
    /// Nobody can see it.
    #[default]
    Off,
    /// It may be seen soon, and should be right from the start then.
    Now,
    /// It is on the screen.
    Often,
}

impl Pace {
    fn wait(self) -> Option<Duration> {
        match self {
            Self::Off => None,
            Self::Now => Some(Duration::from_secs(2)),
            Self::Often => Some(Duration::from_millis(500)),
        }
    }
}

pub type Now = (Option<Song>, Option<(f32, bool)>);

/// Volume moves in steps of a twentieth, and lands on whole steps.
fn stepped(v: f32, up: bool) -> f32 {
    let n = v * 20.0;
    (if up { (n + 0.01).floor() + 1.0 } else { (n - 0.01).ceil() - 1.0 } / 20.0).clamp(0.0, 1.0)
}

/// A name to show for the app that is playing, from the id Windows gives it.
pub fn app_name(id: &str) -> String {
    let low = id.to_lowercase();
    // The player behind the tile YouTube.
    if low.contains("vacuumtube") {
        return "YouTube".into();
    }
    // Firefox has a number that is made from its folder.
    if id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return "Firefox".into();
    }
    // "Spotify.exe", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Chrome", "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"
    let s = match id.split_once('!') {
        Some((package, "App")) => package.split('_').next().and_then(|p| p.rsplit('.').next()).unwrap_or(package),
        _ => id.rsplit(['!', '\\']).next().unwrap_or(id),
    };
    let s = s.strip_suffix(".exe").unwrap_or(s);
    // A website that a browser has made an app of: "Chrome._crx_cinhimbnkkaeohfgghhklpknlkffjgod"
    let s = s.split_once("._crx_").map_or(s, |p| p.0);
    // "com.hkamori.liner"
    let s = if ["com.", "org.", "net.", "io.", "app."].iter().any(|p| low.starts_with(p)) { s.rsplit('.').next().unwrap_or(s) } else { s };
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// Programs that are for music, unlike a browser, which may be playing anything.
fn for_music(app: &str) -> bool {
    const ALL: [&str; 14] =
        ["spotify", "applemusic", "itunes", "liner", "tidal", "deezer", "soundcloud", "amazonmusic", "qobuz", "youtubemusic", "foobar2000", "musicbee", "aimp", "winamp"];
    let plain: String = app.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    ALL.iter().any(|a| plain.contains(a))
}

/// Something that can play.
#[derive(Clone, Debug, Default)]
struct Player {
    app: String,
    playing: bool,
    /// Windows thinks that it is the one to control.
    current: bool,
}

/// Which one to show. What plays comes first, and music before a video that is on as well. What was shown `last` stays, so
/// that it does not go back and forth between two, and pressing play goes to what was paused.
fn choose(all: &[Player], last: &str) -> Option<usize> {
    let rank = |p: &Player| {
        let (music, same) = (for_music(&p.app), p.app == last);
        if p.playing { (true, music, same, p.current) } else { (false, same, music, p.current) }
    };
    (0..all.len()).rev().max_by_key(|&i| rank(&all[i]))
}

/// Where a song is now, in seconds. All times are those of Windows, in ten millionths of a second, and `said` is when the app
/// told its `position` last. A whole second less or more in any of them shows: the time would go back and forth.
fn place(position: i64, start: i64, said: i64, now: i64, playing: bool) -> f64 {
    let since = if playing && said > 0 { (now - said).clamp(0, 86_400 * 10_000_000) } else { 0 };
    (position - start + since) as f64 / 1e7
}

/// Keeps showing a song while Windows has none for a moment, as happens between two of them.
#[derive(Default)]
struct Steady {
    song: Option<Song>,
    /// When it was heard last, in seconds.
    at: f64,
    /// A button for the player was pressed here, so what comes next is meant.
    pressed: f64,
}

impl Steady {
    /// For how long nothing at all may be heard of it.
    const GAP: f64 = 3.0;
    /// For how long it may seem to be paused, as some are while they load the next one.
    const PAUSE: f64 = 1.2;

    fn hear(&mut self, new: Option<Song>, now: f64) -> Option<Song> {
        let new = new.filter(|s| !s.title.is_empty());
        let was = self.song.as_ref().filter(|s| s.playing && now - self.pressed > Self::PAUSE);
        let keep = was.filter(|old| match &new {
            None => now - self.at < Self::GAP,
            Some(n) => !n.playing && n.app == old.app && now - self.at < Self::PAUSE,
        });
        if let Some(old) = keep {
            let at = old.at + now - self.at;
            return Some(Song { at: if old.length > 0.0 { at.min(old.length) } else { at }, ..old.clone() });
        }
        (self.song, self.at) = (new.clone(), now);
        new
    }
}

/// Starts a thread that looks now and then while it is watched, and sleeps otherwise.
/// `send` returns false once the app has closed.
pub fn start(dir: PathBuf, send: impl Fn(Now) -> bool + Send + 'static) -> mpsc::Sender<Ask> {
    let (tx, rx) = mpsc::channel();
    #[cfg(windows)]
    std::thread::spawn(move || win::run(dir, rx, send));
    #[cfg(not(windows))]
    drop((dir, rx, send));
    tx
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};
    use windows::{
        Media::Control::{
            GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
        },
        Storage::Streams::DataReader,
        Win32::{
            Media::Audio::{Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender},
            System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
        },
        core::Result,
    };

    /// The cover last read, so that it is only read again when the song changes.
    #[derive(Default)]
    struct Cover {
        of: String,
        file: Option<PathBuf>,
        looks: u8,
    }

    pub fn run(dir: PathBuf, rx: mpsc::Receiver<Ask>, send: impl Fn(Now) -> bool) {
        // SAFETY: the first COM call on a thread of our own.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let t0 = Instant::now();
        let mut manager = None;
        let mut cover = Cover::default();
        let mut pace = Pace::Off;
        let (mut steady, mut last, mut told) = (Steady { pressed: f64::MIN, ..Default::default() }, String::new(), None);
        loop {
            let ask = match pace.wait() {
                Some(t) => match rx.recv_timeout(t) {
                    Ok(a) => Some(a),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(_) => return,
                },
                None => match rx.recv() {
                    Ok(a) => Some(a),
                    Err(_) => return,
                },
            };
            if manager.is_none() {
                manager = Manager::RequestAsync().and_then(|m| m.join()).inspect_err(|e| crate::note!(Warn, "media", "Windows does not say what is playing"; error = e)).ok();
            }
            let session = match manager.as_ref().map(|m| pick(m, &last)) {
                Some(Ok(s)) => s,
                // Ask for a new one the next time.
                Some(Err(e)) => {
                    crate::note!(Debug, "media", "Windows does not tell who can play"; error = e);
                    manager = None;
                    None
                }
                None => None,
            };
            match ask {
                Some(Ask::Watch(p)) => pace = p,
                Some(Ask::Press(k)) => {
                    steady.pressed = t0.elapsed().as_secs_f64();
                    if let Err(e) = press(k, session.as_ref().map(|s| &s.0)) {
                        crate::note!(Warn, "media", "a button for the player did nothing"; error = e);
                    }
                    // Give the app a moment to react before looking.
                    std::thread::sleep(Duration::from_millis(60));
                }
                None => {}
            }
            if pace == Pace::Off {
                continue;
            }
            let heard = session.and_then(|(s, app)| {
                let song = song(&s, &app, &dir, &mut cover).inspect_err(|e| crate::note!(Debug, "media", "a song could not be read"; app = app, error = e)).ok();
                last = app;
                song
            });
            if let Some(s) = &heard {
                crate::note!(Debug, "media", "a song was heard"; at = format!("{:.3}", s.at), length = s.length as u64, playing = s.playing);
            }
            let now = steady.hear(heard, t0.elapsed().as_secs_f64());
            let new = now.as_ref().map(|s| (s.app.clone(), s.playing));
            if new != told {
                // installer/song.ps1 reads this.
                let (app, playing) = new.clone().unwrap_or_default();
                crate::note!(Info, "media", "what plays is another one now"; app = app, playing = playing);
                told = new;
            }
            if !send((now, volume().ok())) {
                return;
            }
        }
    }

    /// The one to show, with the name that Windows has for its app.
    fn pick(m: &Manager, last: &str) -> Result<Option<(Session, String)>> {
        let name = |s: &Session| s.SourceAppUserModelId().map(|n| n.to_string_lossy()).unwrap_or_default();
        let current = m.GetCurrentSession().ok().map(|s| name(&s));
        let all: Vec<_> = m.GetSessions()?.into_iter().map(|s| (name(&s), s)).map(|(n, s)| (s, n)).collect();
        // While it changes to the next song it plays on.
        let plays = |s: &Session| s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == Status::Playing || s == Status::Changing);
        let players: Vec<_> = all.iter().map(|(s, app)| Player { app: app.clone(), playing: plays(s), current: current.as_ref() == Some(app) }).collect();
        Ok(choose(&players, last).and_then(|i| all.into_iter().nth(i)))
    }

    fn song(s: &Session, app: &str, dir: &std::path::Path, cover: &mut Cover) -> Result<Song> {
        let p = s.TryGetMediaPropertiesAsync()?.join()?;
        let t = s.GetTimelineProperties()?;
        let (title, artist) = (p.Title()?.to_string_lossy(), p.Artist().unwrap_or_default().to_string_lossy());
        let status = s.GetPlaybackInfo()?.PlaybackStatus()?;
        let playing = status == Status::Playing || status == Status::Changing;
        // The position was true when the app last said so. Windows counts from the year 1601.
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| (d.as_nanos() / 100) as i64) + 116_444_736_000_000_000;
        let start = t.StartTime()?.ticks();
        let at = place(t.Position()?.ticks(), start, t.LastUpdatedTime()?.ticks(), now, playing);
        // Covers often arrive a little after the title, so look a few times.
        let of = format!("{title}\n{artist}");
        if cover.of != of {
            *cover = Cover { of, file: None, looks: 0 };
        }
        if cover.looks < 6 {
            cover.looks += 1;
            if let Ok(b) = picture(&p) {
                let hash = b.iter().fold(0xcbf29ce484222325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3));
                let file = dir.join(format!("playing-{hash:016x}"));
                if file.is_file() || (std::fs::create_dir_all(dir).is_ok() && std::fs::write(&file, b).is_ok()) {
                    cover.file = Some(file);
                }
            }
        }
        Ok(Song { title, artist, app: app.into(), cover: cover.file.clone(), at, length: (t.EndTime()?.ticks() - start) as f64 / 1e7, playing })
    }

    fn picture(p: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties) -> Result<Vec<u8>> {
        let s = p.Thumbnail()?.OpenReadAsync()?.join()?;
        let n = (s.Size()? as u32).min(12 << 20);
        let r = DataReader::CreateDataReader(&s.GetInputStreamAt(0)?)?;
        let n = r.LoadAsync(n)?.join()?;
        let mut b = vec![0; n as usize];
        r.ReadBytes(&mut b)?;
        Ok(b)
    }

    fn speakers() -> Result<IAudioEndpointVolume> {
        // SAFETY: plain COM calls.
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)
        }
    }

    fn volume() -> Result<(f32, bool)> {
        let s = speakers()?;
        // SAFETY: as above.
        unsafe { Ok((s.GetMasterVolumeLevelScalar()?, s.GetMute()?.as_bool())) }
    }

    /// Ask the app that plays, or Windows for the volume. No key presses are made up.
    fn press(k: MediaKey, s: Option<&Session>) -> Result<()> {
        let none = || windows::core::Error::from(windows::Win32::Foundation::E_FAIL);
        let done = |b: bool| if b { Ok(()) } else { Err(none()) };
        match k {
            MediaKey::PlayPause => done(s.ok_or_else(none)?.TryTogglePlayPauseAsync()?.join()?),
            MediaKey::Next => done(s.ok_or_else(none)?.TrySkipNextAsync()?.join()?),
            MediaKey::Previous => done(s.ok_or_else(none)?.TrySkipPreviousAsync()?.join()?),
            // SAFETY: plain COM calls; no event context is needed.
            MediaKey::Mute => unsafe {
                let v = speakers()?;
                v.SetMute(!v.GetMute()?.as_bool(), std::ptr::null())
            },
            MediaKey::VolumeUp | MediaKey::VolumeDown => unsafe {
                let v = speakers()?;
                let up = k == MediaKey::VolumeUp;
                if up {
                    v.SetMute(false, std::ptr::null())?;
                }
                v.SetMasterVolumeLevelScalar(stepped(v.GetMasterVolumeLevelScalar()?, up), std::ptr::null())
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_lands_on_whole_steps() {
        assert_eq!([stepped(0.5, true), stepped(0.5, false), stepped(0.52, true), stepped(0.52, false)], [0.55, 0.45, 0.55, 0.5]);
        assert_eq!([stepped(1.0, true), stepped(0.0, false)], [1.0, 0.0]);
    }

    #[test]
    fn apps_have_readable_names() {
        assert_eq!(app_name("Spotify.exe"), "Spotify");
        assert_eq!(app_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
        assert_eq!(app_name("chrome"), "Chrome");
        assert_eq!(app_name("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"), "AppleMusicWin");
        assert_eq!(app_name("rocks.shy.VacuumTube"), "YouTube");
        assert_eq!(app_name("308046B0AF4A39CB"), "Firefox");
        assert_eq!(app_name("com.hkamori.liner"), "Liner");
        assert_eq!(app_name("Chrome._crx_cinhimbnkkaeohfgghhklpknlkffjgod"), "Chrome");
    }

    #[test]
    fn the_time_of_a_song_goes_as_fast_as_the_clock() {
        // An app said 41.3 seconds at a time that is not a whole second, and it is looked at twice a second.
        let second = 10_000_000;
        let (at, said) = (413_000_000, 133_800_000_000_000_000 + 7_000_000);
        let seen: Vec<f64> = (0..20).map(|i| place(at, 0, said, said + i * second / 2, true)).collect();
        assert!(seen.iter().enumerate().all(|(i, s)| (s - 41.3 - i as f64 / 2.0).abs() < 1e-6), "{seen:?}");
        assert_eq!(place(at, 0, said, said + 9 * second, false), 41.3, "it is paused");
        assert_eq!(place(at, 0, 0, said, true), 41.3, "the app did not say when that was");
        assert_eq!(place(at, 13_000_000, said, said - second, true), 40.0, "the clock was put back");
    }

    #[test]
    fn a_song_stays_while_the_next_one_loads() {
        let song = |title: &str, at, playing| Some(Song { title: title.into(), app: "Spotify".into(), at, length: 60.0, playing, ..Default::default() });
        let mut s = Steady { pressed: f64::MIN, ..Default::default() };
        assert_eq!(s.hear(None, 0.0), None);
        assert_eq!(s.hear(song("One", 50.0, true), 1.0), song("One", 50.0, true));
        // Windows has nothing, a song without a name, or one that is not playing yet. The time goes on, up to the end.
        assert_eq!(s.hear(None, 1.5), song("One", 50.5, true));
        assert_eq!(s.hear(song("", 0.0, true), 2.0), song("One", 51.0, true));
        assert_eq!(s.hear(song("Two", 0.0, false), 2.1), song("One", 51.1, true));
        assert_eq!(s.hear(song("Two", 0.5, true), 2.5), song("Two", 0.5, true));
        // It really is over, or paused.
        assert!(s.hear(None, 5.4).is_some() && s.hear(None, 5.6).is_none());
        s.hear(song("Three", 1.0, true), 6.0);
        assert_eq!(s.hear(song("Three", 1.0, false), 7.5), song("Three", 1.0, false));
        assert_eq!(s.hear(None, 7.6), None, "a paused one is gone at once");
        // Pause was pressed here, and another app that is paused is no gap.
        s.hear(song("Four", 1.0, true), 9.0);
        s.pressed = 9.1;
        assert_eq!(s.hear(song("Four", 1.1, false), 9.2), song("Four", 1.1, false));
        s.pressed = f64::MIN;
        s.hear(song("Five", 1.0, true), 20.0);
        let other = Some(Song { title: "Six".into(), app: "Chrome".into(), ..Default::default() });
        assert_eq!(s.hear(other.clone(), 20.1), other);
    }

    #[test]
    fn one_player_is_shown_and_not_two_in_turn() {
        let p = |app: &str, playing, current| Player { app: app.into(), playing, current };
        let chosen = |all: &[Player], last: &str| choose(all, last).map(|i| all[i].app.clone()).unwrap_or_default();
        assert_eq!(chosen(&[], ""), "");
        assert_eq!(chosen(&[p("Chrome", false, true), p("VLC", true, false)], ""), "VLC", "what plays");
        assert_eq!(chosen(&[p("Chrome", true, true), p("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", true, false)], "Chrome"), "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "music before a video");
        // Windows changes its mind about which one is the current one.
        for now in [true, false] {
            assert_eq!(chosen(&[p("Chrome", true, now), p("VLC", true, !now)], "VLC"), "VLC");
            assert_eq!(chosen(&[p("Chrome", false, now), p("Spotify.exe", false, !now)], "Chrome"), "Chrome", "play goes to what was paused");
        }
        assert_eq!(chosen(&[p("Chrome", false, false), p("VLC", false, true)], ""), "VLC");
    }
}
