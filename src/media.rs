//! What is playing on this PC, in whichever app, and how loud: for the player in the Guide.
use crate::guide::{MediaKey, Song};
use std::{path::PathBuf, sync::mpsc};

#[cfg_attr(not(windows), allow(dead_code))]
pub enum Ask {
    /// Whether anyone is looking.
    Watch(bool),
    Press(MediaKey),
}

pub type Now = (Option<Song>, Option<(f32, bool)>);

/// Volume moves in steps of a twentieth, and lands on whole steps.
#[cfg_attr(not(windows), allow(dead_code))]
fn stepped(v: f32, up: bool) -> f32 {
    let n = v * 20.0;
    (if up { (n + 0.01).floor() + 1.0 } else { (n - 0.01).ceil() - 1.0 } / 20.0).clamp(0.0, 1.0)
}

/// A name to show for the app that is playing, from the id Windows gives it.
pub fn app_name(id: &str) -> String {
    // "Spotify.exe", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Chrome"
    let s = id.rsplit(['!', '\\']).next().unwrap_or(id);
    let s = s.strip_suffix(".exe").unwrap_or(s);
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// Starts a thread that looks twice a second while it is watched, and sleeps otherwise.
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
    use std::time::Duration;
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
        let mut manager = None;
        let mut cover = Cover::default();
        let mut watched = false;
        loop {
            let ask = if watched {
                match rx.recv_timeout(Duration::from_millis(500)) {
                    Ok(a) => Some(a),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(_) => return,
                }
            } else {
                match rx.recv() {
                    Ok(a) => Some(a),
                    Err(_) => return,
                }
            };
            if manager.is_none() {
                manager = Manager::RequestAsync().and_then(|m| m.join()).inspect_err(|e| crate::note!(Warn, "media", "Windows does not say what is playing"; error = e)).ok();
            }
            let session = manager.as_ref().and_then(pick);
            match ask {
                Some(Ask::Watch(on)) => watched = on,
                Some(Ask::Press(k)) => {
                    if let Err(e) = press(k, session.as_ref()) {
                        crate::note!(Warn, "media", "a button for the player did nothing"; error = e);
                    }
                    // Give the app a moment to react before looking.
                    std::thread::sleep(Duration::from_millis(60));
                }
                None => {}
            }
            if watched && !send((session.and_then(|s| song(&s, &dir, &mut cover).ok()), volume().ok())) {
                return;
            }
        }
    }

    /// The one Windows considers current, unless that is silent and another is playing.
    fn pick(m: &Manager) -> Option<Session> {
        let playing = |s: &Session| s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == Status::Playing);
        let current = m.GetCurrentSession().ok();
        if current.as_ref().is_some_and(playing) {
            return current;
        }
        let other = m.GetSessions().ok().and_then(|all| all.into_iter().find(playing));
        other.or(current)
    }

    fn song(s: &Session, dir: &std::path::Path, cover: &mut Cover) -> Result<Song> {
        let p = s.TryGetMediaPropertiesAsync()?.join()?;
        let t = s.GetTimelineProperties()?;
        let secs = |ticks: i64| ticks as f64 / 1e7;
        let (title, artist) = (p.Title()?.to_string_lossy(), p.Artist().unwrap_or_default().to_string_lossy());
        let playing = s.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing;
        let start = t.StartTime()?.ticks();
        let mut at = secs(t.Position()?.ticks() - start);
        // The position was true when the app last said so.
        let said = t.LastUpdatedTime()?.ticks();
        if playing && said > 0 {
            let now = crate::library::unix_now() as f64 + 11_644_473_600.0;
            at += (now - secs(said)).clamp(0.0, 86_400.0);
        }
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
        Ok(Song { title, artist, app: s.SourceAppUserModelId()?.to_string_lossy(), cover: cover.file.clone(), at, length: secs(t.EndTime()?.ticks() - start), playing })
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
    }
}
