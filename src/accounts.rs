//! Which Steam account belongs to whom, and the form for someone new, who gets one of these and an
//! Xbox 360 profile along with the rest.
use crate::{
    audio::Sound,
    lists::{Choice, EntryFor, Pick, Purpose},
    note,
    settings::{Item, Page},
    shelf::Screen,
    state::{Effect, Profile, State},
    t,
    xbox::{profile, work::Id},
};

/// The profile of whoever is signed in to Steam, which need not be the one using the dashboard.
pub const MY_PAGE: &str = "steam://url/SteamIDMyProfile";

/// Someone who has used Steam on this PC.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Account {
    pub id: u64,
    pub profile: Profile,
}

/// What is known so far of a profile that is being made.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Newcomer {
    pub name: String,
    pub steam: Option<u64>,
    /// Without a number until Xenia has it.
    pub xbox: Id,
}

pub const FORM: &[Item] = &[
    Item::NewName,
    Item::Xbox(crate::xbox::menu::Row::Country),
    Item::Xbox(crate::xbox::menu::Row::Language),
    Item::NewSteam,
    Item::NewDone,
];

impl State {
    /// The Steam account of the one using the dashboard.
    pub fn steam_id(&self) -> Option<u64> {
        self.people.list.iter().find(|p| p.id == self.people.current).filter(|_| !self.signed_out)?.linked()
    }

    pub fn account(&self, id: u64) -> Option<&Account> {
        self.accounts.iter().find(|a| a.id == id)
    }

    /// What to call an account, also one whose name is not known.
    pub fn account_name(&self, id: Option<u64>) -> String {
        let Some(id) = id else { return t!("Not linked") };
        self.account(id).map(|a| a.profile.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| t!("A Steam account"))
    }

    /// These accounts are on this PC, and Steam is signed in to that one. What was known of them stays
    /// until there is something newer.
    pub fn steam_found(&mut self, found: Vec<Account>, signed_in: Option<u64>) {
        for new in found {
            match self.accounts.iter_mut().find(|a| a.id == new.id) {
                Some(a) => {
                    if !new.profile.name.is_empty() {
                        a.profile.name = new.profile.name;
                    }
                    a.profile.picture = new.profile.picture.or(a.profile.picture.take());
                }
                None => self.accounts.push(new),
            }
        }
        self.steam_now = signed_in;
        if let Some(id) = signed_in
            && self.account(id).is_none()
        {
            self.accounts.push(Account { id, ..Default::default() });
        }
        self.adopt_steam();
        self.follow_steam();
    }

    /// Before profiles had an account of their own, everyone saw that of the PC. It stays with whoever had
    /// the dashboard first, unless they decided otherwise.
    pub(crate) fn adopt_steam(&mut self) {
        let Some(id) = self.steam_now.filter(|_| !self.welcome) else { return };
        if let Some(p) = self.people.list.iter_mut().find(|p| p.id.is_empty() && p.steam.is_none()) {
            p.steam = Some(id);
            note!(Info, "steam", "the first profile has the Steam account of this PC");
            self.fx.push(Effect::SavePeople);
            // The friends can be asked for now.
            self.friends.stage = Default::default();
        }
    }

    /// The name and picture that stand in for those of the user's own.
    fn follow_steam(&mut self) {
        self.profile = self.steam_id().map(|id| self.account(id).map(|a| a.profile.clone()).unwrap_or_default());
    }

    /// Forget what belongs to an account or a person, as there is another one now.
    pub(crate) fn start_afresh(&mut self) {
        // Answers that are still on their way are for the one before.
        self.last_turn += 1;
        self.turn = self.last_turn;
        (self.friends, self.achievements) = Default::default();
        self.follow_steam();
        if self.steam_id().is_none() {
            self.friends.stage = crate::friends::Stage::NotLinked;
        }
        // The tile in focus may have been a friend.
        for i in 0..self.layout.tabs.len() {
            if !self.shown(&self.layout.tabs[i].tiles[self.focus[i]]) {
                self.focus[i] = 0;
            }
        }
    }

    /// Choose who it is first, if nobody is signed in.
    pub(crate) fn must_sign_in(&mut self, now: f64) -> bool {
        if self.signed_out {
            self.say("Sign in first", now);
            self.open_people(now);
        }
        self.signed_out
    }

    /// The list of Steam accounts, for the one using the dashboard or for someone new.
    pub(crate) fn open_accounts(&mut self, new: bool, now: f64) {
        if !new && self.must_sign_in(now) {
            return;
        }
        self.fx.push(Effect::FindSteam);
        let have = if new { self.newcomer.as_ref().and_then(|n| n.steam) } else { self.steam_id() };
        self.open_chooser(Purpose::Steam { new }, now);
        let at = self.accounts.iter().position(|a| Some(a.id) == have.or(self.steam_now)).unwrap_or(0);
        self.list_select(at, true, now);
    }

    pub(crate) fn account_choices(&self, new: bool) -> Vec<Choice> {
        let mine = if new { self.newcomer.as_ref().and_then(|n| n.steam) } else { self.steam_id() };
        let others = |id| self.people.list.iter().any(|p| p.linked() == Some(id) && (new || p.id != self.people.current));
        let mut v: Vec<Choice> = self
            .accounts
            .iter()
            .map(|a| Choice {
                label: self.account_name(Some(a.id)),
                note: match a.id {
                    id if mine == Some(id) => "Linked",
                    id if others(id) => "Linked to another profile",
                    id if self.steam_now == Some(id) => "Signed in to Steam now",
                    _ => "",
                },
                icon: Some(a.profile.picture.as_ref().map_or("icon:person".into(), |p| p.to_string_lossy().into_owned())),
                what: Pick::Steam(Some(a.id)),
            })
            .collect();
        let label = if mine.is_some() && !new { t!("Unlink {}", self.account_name(mine)) } else { t!("No Steam account") };
        v.push(Choice { label, note: "", icon: Some("icon:close".into()), what: Pick::Steam(None) });
        v
    }

    pub(crate) fn chose_account(&mut self, new: bool, id: Option<u64>, now: f64) {
        self.pop_screen(now);
        match &mut self.newcomer {
            Some(n) if new => n.steam = id,
            _ if new => {}
            _ => self.link_steam(id, now),
        }
    }

    /// Tie the one using the dashboard to an account, or to none.
    pub(crate) fn link_steam(&mut self, id: Option<u64>, now: f64) {
        if self.signed_out || self.steam_id() == id {
            return;
        }
        let before = self.gamertag();
        let me = self.people.current.clone();
        let Some(p) = self.people.list.iter_mut().find(|p| p.id == me) else { return };
        p.steam = Some(id.unwrap_or(0));
        if id.is_some() {
            p.plain = false;
        }
        note!(Info, "steam", "changed which account a profile has"; linked = id.is_some());
        self.start_afresh();
        if id.is_none() && self.settings.gamertag.is_empty() {
            // They are still called the same.
            self.settings.gamertag = before.clone();
            self.fx.push(Effect::SaveSettings);
        }
        self.note_name();
        self.fx.extend([Effect::SavePeople, Effect::Pictures, Effect::FindSteam]);
        self.say(if id.is_some() { t!("{} is your Steam account now", self.account_name(id)) } else { t!("Your Steam account is unlinked") }, now);
        self.first_friends(now);
        self.follow_name(&before, now);
    }

    /// Ask for the rest of what a new profile needs. Everything has a good guess in it already.
    pub(crate) fn open_newcomer(&mut self, name: String, now: f64) {
        self.xbox.form = self.default_xbox(&name);
        let taken = |id: &u64| self.people.list.iter().any(|p| p.linked() == Some(*id));
        self.newcomer = Some(Newcomer { steam: self.steam_now.filter(|i| !taken(i)), name, xbox: Id::default() });
        self.open_page(Page::NewPerson, now);
        if let Some(Screen::Settings(_, l)) = self.screens.last_mut() {
            l.sel = FORM.len() - 1;
        }
    }

    /// A name was typed: for a new profile, or for the one that is being filled in.
    pub(crate) fn named_person(&mut self, name: String, now: f64) {
        let open = matches!(self.screens.last(), Some(Screen::Settings(Page::NewPerson, _)));
        match self.newcomer.as_mut().filter(|_| open) {
            Some(n) => n.name = name,
            None => self.open_newcomer(name, now),
        }
    }

    pub(crate) fn use_new(&mut self, i: Item, now: f64) {
        let Some(n) = &self.newcomer else { return };
        match i {
            Item::NewName => self.open_entry(EntryFor::Person, n.name.clone(), now),
            Item::NewSteam => self.open_accounts(true, now),
            _ => {
                let Some(mut n) = self.newcomer.take() else { return };
                // The same name in both, as far as the console allows it.
                n.xbox = Id { xuid: String::new(), gamertag: profile::suggest(&n.name), ..self.xbox.form.clone() };
                note!(Info, "profile", "making a profile"; first = self.welcome, steam = n.steam.is_some(), country = n.xbox.country, language = n.xbox.language);
                self.play(Sound::Select);
                if self.welcome { self.welcome_as(n, now) } else { self.fx.push(Effect::AddPerson(Box::new(n))) }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        friends::{Friend, Reply, Stage},
        library::Book,
        people::Person,
        state::{Action, Settings, tests::state},
    };

    pub const ANN: u64 = 76_561_197_960_265_729;
    pub const BEN: u64 = 76_561_197_960_265_730;

    pub fn account(id: u64, name: &str) -> Account {
        Account { id, profile: Profile { name: name.into(), picture: None } }
    }
    /// Two people, of whom Ann has the account that Steam is signed in to.
    fn two() -> State {
        let mut s = state();
        s.settings.steam_key = "k".into();
        s.people.list.push(Person { id: "2".into(), name: "Ben".into(), ..Default::default() });
        s.steam_found(vec![account(ANN, "Ann"), account(BEN, "Benno")], Some(ANN));
        s.first_friends(1.0);
        s.friends_reply(Reply::Online { friends: vec![Friend { id: "1".into(), name: "Zoe".into(), status: "Online", ..Default::default() }], total: 1 }, 2.0);
        s.take_effects();
        s
    }
    fn become_ben(s: &mut State, now: f64) {
        s.become_person("2".into(), Settings { gamertag: "Ben".into(), steam_key: "k".into(), ..Default::default() }, Book::default(), now);
    }
    fn labels(s: &State, new: bool) -> Vec<(String, &'static str)> {
        s.choices(&Purpose::Steam { new }).into_iter().map(|c| (c.label, c.note)).collect()
    }
    fn choose(s: &mut State, label: &str, now: f64) {
        let Some(Screen::Chooser(p, _)) = s.screens.last() else { panic!("no list") };
        let i = s.choices(p).iter().position(|c| c.label == label).unwrap_or_else(|| panic!("no {label}"));
        s.list_select(i, true, now);
        s.input(Action::Activate, now);
    }

    #[test]
    fn the_account_of_the_pc_stays_with_the_first_profile() {
        let mut s = state();
        s.first_friends(0.0);
        assert_eq!(s.friends.stage, Stage::NotLinked);
        s.steam_found(vec![account(ANN, "Ann")], Some(ANN));
        assert_eq!((s.steam_id(), s.gamertag().as_str()), (Some(ANN), "Ann"));
        assert!(s.take_effects().contains(&Effect::SavePeople));
        assert_ne!(s.friends.stage, Stage::NotLinked);
        // Someone else signs in to Steam. That does not change who this is.
        s.steam_found(vec![account(BEN, "Benno")], Some(BEN));
        assert_eq!((s.steam_id(), s.gamertag().as_str()), (Some(ANN), "Ann"));
        // Unlinked on purpose is not the same as never asked.
        s.link_steam(None, 1.0);
        s.steam_found(vec![], Some(ANN));
        assert_eq!((s.steam_id(), s.profile.clone(), s.gamertag().as_str()), (None, None, "Ann"), "and the name stays");
    }

    #[test]
    fn nobody_sees_the_friends_of_someone_else() {
        let mut s = two();
        assert_eq!(s.friends.online.len(), 1);
        let turn = s.turn;
        become_ben(&mut s, 3.0);
        assert!(s.friends.online.is_empty() && s.turn != turn, "an answer that was on its way is not for Ben");
        assert_eq!(s.friends.stage, Stage::NotLinked);
        assert!(!s.take_effects().contains(&Effect::Friends) && s.friends_due().is_none());
        s.open_friends(4.0);
        s.input(Action::Activate, 5.0);
        assert_eq!(labels(&s, false), [("Ann".into(), "Linked to another profile"), ("Benno".into(), ""), ("No Steam account".into(), "")]);
        choose(&mut s, "Benno", 6.0);
        let fx = s.take_effects();
        assert!([Effect::Friends, Effect::SavePeople, Effect::Pictures].iter().all(|e| fx.contains(e)), "{fx:?}");
        assert_eq!((s.steam_id(), s.people.list[0].linked(), s.gamertag().as_str()), (Some(BEN), Some(ANN), "Ben"));
        s.link_steam(None, 7.0);
        assert_eq!((s.steam_id(), s.friends.stage), (None, Stage::NotLinked));
    }

    #[test]
    fn my_profile_is_the_page_of_the_linked_account() {
        let mut s = two();
        let page = |s: &mut State| s.take_effects().into_iter().find_map(|e| if let Effect::Open { target, .. } = e { Some(target) } else { None });
        s.run(crate::state::TileAction::Open(MY_PAGE.into()), 3.0);
        assert_eq!(page(&mut s), Some(format!("steam://url/SteamIDPage/{ANN}")));
        become_ben(&mut s, 4.0);
        s.run(crate::state::TileAction::Open(MY_PAGE.into()), 5.0);
        assert_eq!(page(&mut s), None);
        assert!(matches!(s.screens.last(), Some(Screen::Chooser(Purpose::Steam { new: false }, _))));
    }

    #[test]
    fn a_new_profile_is_one_name_and_one_press() {
        let mut s = two();
        s.create_person(10.0);
        "Zoë".chars().for_each(|c| s.type_char(c));
        s.finish_entry(11.0);
        assert!(matches!(s.screens.last(), Some(Screen::Settings(Page::NewPerson, l)) if l.sel == FORM.len() - 1));
        assert_eq!(s.newcomer.as_ref().unwrap().steam, None, "that account is Ann's");
        s.open_accounts(true, 12.0);
        choose(&mut s, "Benno", 13.0);
        s.chose_xbox(Purpose::Country, 0, 13.5);
        s.open_page(Page::NewPerson, 14.0);
        if let Some(Screen::Settings(_, l)) = s.screens.last_mut() {
            l.sel = FORM.len() - 1;
        }
        s.take_effects();
        s.input(Action::Activate, 15.0);
        let fx = s.take_effects();
        let Some(Effect::AddPerson(n)) = fx.iter().find(|e| matches!(e, Effect::AddPerson(_))) else { panic!("{fx:?}") };
        assert_eq!((n.name.as_str(), n.steam, n.xbox.gamertag.as_str(), n.xbox.xuid.as_str(), n.xbox.country), ("Zoë", Some(BEN), "Zoe", "", profile::COUNTRIES[0].0));
    }

    #[test]
    fn the_name_can_still_be_changed_in_the_form() {
        let mut s = two();
        s.named_person("Zoe".into(), 10.0);
        s.use_new(Item::NewName, 11.0);
        s.type_char('y');
        s.finish_entry(12.0);
        assert_eq!((s.screens.len(), s.newcomer.as_ref().unwrap().name.as_str()), (1, "Zoey"));
    }
}
