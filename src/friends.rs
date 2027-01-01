//! Friends on Steam who are online, asked for with the user's own Steam Web API key.
use crate::{
    audio::Sound,
    lists::Keys,
    shelf::Screen,
    state::{Action, Effect, State, What},
};
use serde_json::Value;
use std::path::PathBuf;

pub const KEY_PAGE: &str = "https://steamcommunity.com/dev/apikey";
/// How often to ask again while friends are on screen.
const EVERY: f64 = 60.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Friend {
    pub id: String,
    pub name: String,
    /// The address of the picture, then the file once it is here.
    pub picture: String,
    pub avatar: Option<PathBuf>,
    pub status: &'static str,
    pub game: Option<String>,
    /// Opens the game they are in, if it lets others join.
    pub join: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    NoKey,
    /// The one using the dashboard has no Steam account, or nobody is.
    NotLinked,
    Refused,
    Busy,
    Ready,
    Failed(&'static str),
}

#[derive(Clone, Default)]
pub struct Friends {
    pub online: Vec<Friend>,
    pub total: usize,
    pub stage: Stage,
    /// When Steam was last asked.
    pub(crate) asked: Option<f64>,
}

#[derive(Debug)]
pub enum Reply {
    Online { friends: Vec<Friend>, total: usize },
    Avatar(String, PathBuf),
    BadKey,
    Failed(&'static str),
}

/// Read Steam's answer about up to a hundred people, leaving out those who are offline.
pub fn read(v: &Value) -> Vec<Friend> {
    let text = |p: &Value, k: &str| p[k].as_str().filter(|s| !s.is_empty()).map(String::from);
    let one = |p: &Value| {
        let status = match p["personastate"].as_u64()? {
            0 => return None,
            2 => "Busy",
            3 => "Away",
            4 => "Snooze",
            _ => "Online",
        };
        let id = text(p, "steamid")?;
        let join = text(p, "lobbysteamid").and_then(|l| Some(format!("steam://joinlobby/{}/{l}/{id}", text(p, "gameid")?)));
        Some(Friend { name: text(p, "personaname")?, picture: text(p, "avatarfull").unwrap_or_default(), avatar: None, status, game: text(p, "gameextrainfo"), join, id })
    };
    v["response"]["players"].as_array().into_iter().flatten().filter_map(one).collect()
}

/// Those in a game first, then online, then away; each from A to Z.
pub fn order(v: &mut [Friend]) {
    v.sort_by_cached_key(|f| (f.game.is_none(), f.status != "Online", f.name.to_lowercase()));
}

impl State {
    /// Ask, unless that was only a moment ago.
    pub(crate) fn look_for_friends(&mut self, now: f64) {
        if self.steam_id().is_none() {
            self.friends.stage = Stage::NotLinked;
            return;
        }
        if self.settings.steam_key.is_empty() {
            if self.friends.stage != Stage::Refused {
                self.friends.stage = Stage::NoKey;
            }
            return;
        }
        if self.friends.asked.is_some_and(|t| now < t + 10.0) {
            return;
        }
        self.friends.asked = Some(now);
        if self.friends.stage != Stage::Ready {
            self.friends.stage = Stage::Busy;
        }
        self.fx.push(Effect::Friends);
    }

    /// Once at the start, so the Social tab has someone on it.
    pub fn first_friends(&mut self, now: f64) {
        if !self.settings.steam_key.is_empty() || self.steam_id().is_none() {
            self.look_for_friends(now);
        }
    }

    fn friends_on_screen(&self) -> bool {
        matches!(self.screens.last(), Some(Screen::Friends(_)))
            || self.guide.as_ref().is_some_and(|g| g.inner == Some(crate::guide::Inner::Friends))
            || self.screens.is_empty() && self.guide.is_none() && self.layout.tabs[self.tab].key == "social"
    }

    pub(crate) fn friends_due(&self) -> Option<f64> {
        (self.friends_on_screen() && !self.settings.steam_key.is_empty() && self.steam_id().is_some()).then(|| self.friends.asked.map_or(0.0, |t| t + EVERY))
    }

    pub(crate) fn friends_tick(&mut self, now: f64) {
        if self.friends_due().is_some_and(|t| now >= t) {
            self.look_for_friends(now);
        }
    }

    pub fn friends_reply(&mut self, r: Reply, now: f64) {
        match r {
            Reply::Online { mut friends, total } => {
                order(&mut friends);
                for f in &mut friends {
                    f.avatar = self.friends.online.iter().find(|o| o.id == f.id && o.picture == f.picture).and_then(|o| o.avatar.clone());
                }
                (self.friends.online, self.friends.total, self.friends.stage) = (friends, total, Stage::Ready);
                let n = self.friends.online.len();
                if let Some(Screen::Friends(l)) = self.screens.last_mut() {
                    l.sel = l.sel.min(n.saturating_sub(1));
                }
                // The tile in focus may have been a friend who left.
                for i in 0..self.layout.tabs.len() {
                    if !self.shown(&self.layout.tabs[i].tiles[self.focus[i]]) {
                        if i == self.tab { self.set_focus(0, now) } else { self.focus[i] = 0 }
                    }
                }
            }
            Reply::Avatar(id, path) => {
                if let Some(f) = self.friends.online.iter_mut().find(|f| f.id == id) {
                    f.avatar = Some(path);
                }
            }
            Reply::BadKey => {
                self.settings.steam_key.clear();
                self.fx.push(Effect::SaveSettings);
                self.friends.stage = Stage::Refused;
            }
            // Keep showing who was there a minute ago.
            Reply::Failed(_) if self.friends.stage == Stage::Ready => {}
            Reply::Failed(why) => self.friends.stage = Stage::Failed(why),
        }
    }

    pub(crate) fn chat(&mut self, n: usize) {
        if let Some(f) = self.friends.online.get(n) {
            self.fx.push(Effect::Open { target: format!("steam://friends/message/{}", f.id), args: String::new(), what: What::Link });
        }
    }

    pub(crate) fn friends_input(&mut self, a: Action, sel: usize, now: f64) {
        if self.friends.stage == Stage::NotLinked {
            if a == Action::Activate {
                self.play(Sound::Select);
                self.open_accounts(false, now);
            }
            return;
        }
        if matches!(self.friends.stage, Stage::NoKey | Stage::Refused) {
            match a {
                Action::Activate => self.fx.push(Effect::Open { target: KEY_PAGE.into(), args: String::new(), what: What::Link }),
                Action::Details => self.fx.push(Effect::PasteKey(Keys::Steam)),
                _ => return,
            }
            return self.play(Sound::Select);
        }
        let Some(f) = self.friends.online.get(sel) else { return };
        let (join, id) = (f.join.clone(), f.id.clone());
        match a {
            Action::Activate => self.chat(sel),
            Action::Details => match join {
                Some(target) => self.fx.push(Effect::Open { target, args: String::new(), what: What::Link }),
                None => return self.say("They are not in a game you can join", now),
            },
            Action::Search => self.fx.push(Effect::Open { target: format!("steam://url/SteamIDPage/{id}"), args: String::new(), what: What::Link }),
            _ => return,
        }
        self.play(Sound::Select);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Layout, Settings, Wake};
    use serde_json::json;

    fn friend(name: &str, game: Option<&str>, status: &'static str) -> Friend {
        Friend { id: name.into(), name: name.into(), status, game: game.map(String::from), ..Default::default() }
    }

    #[test]
    fn steams_answer_is_read_and_ordered() {
        let v = json!({ "response": { "players": [
            { "steamid": "1", "personaname": "zed", "personastate": 1, "avatarfull": "http://a/1.jpg" },
            { "steamid": "2", "personaname": "Off", "personastate": 0 },
            { "steamid": "3", "personaname": "Amy", "personastate": 3 },
            { "steamid": "4", "personaname": "Kit", "personastate": 1, "gameextrainfo": "Portal 2", "gameid": "620", "lobbysteamid": "99" },
        ] } });
        let mut f = read(&v);
        order(&mut f);
        assert_eq!(f.iter().map(|f| (&*f.name, f.status)).collect::<Vec<_>>(), [("Kit", "Online"), ("zed", "Online"), ("Amy", "Away")]);
        assert_eq!(f[0].join.as_deref(), Some("steam://joinlobby/620/99/4"));
    }

    #[test]
    fn the_list_asks_for_a_key_then_keeps_itself_up_to_date() {
        let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
        s.people.list[0].steam = Some(1);
        s.tick(1.0);
        s.take_effects();
        s.open_friends(5.0);
        assert_eq!(s.friends.stage, Stage::NoKey);
        s.input(Action::Details, 6.0);
        assert!(s.take_effects().contains(&Effect::PasteKey(Keys::Steam)));
        s.use_key(Keys::Steam, Some(" 0123456789ABCDEF0123456789abcdef\n".into()), 7.0);
        assert!(s.take_effects().contains(&Effect::Friends));
        s.friends_reply(Reply::Online { friends: vec![friend("B", None, "Online"), friend("A", Some("X"), "Online")], total: 9 }, 8.0);
        assert_eq!(s.friends.online[0].name, "A");
        assert_eq!(s.wake(20.0), Wake::At(67.0));
        s.input(Action::Right, 21.0);
        s.take_effects();
        s.tick(67.0);
        assert!(s.take_effects().contains(&Effect::Friends));
        // The friend that was selected has gone.
        s.friends_reply(Reply::Online { friends: vec![friend("A", None, "Online")], total: 9 }, 68.0);
        s.input(Action::Activate, 69.0);
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::Open { target, .. } if target == "steam://friends/message/A")));
        s.input(Action::Back, 70.0);
        s.friends_reply(Reply::BadKey, 71.0);
        assert!(s.settings.steam_key.is_empty() && s.friends.stage == Stage::Refused);
        assert_eq!(s.friends_due(), None);
    }
}
