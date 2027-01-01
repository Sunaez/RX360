# Plan: split screen for games that have none

Two to four people, one PC, one screen, from RX360 with controllers. Written 31 December 2026, changed 1 January 2027.
**None of this is built yet.** The pictures are mock-ups, drawn by RX360's own screens.

## In short

- [Nucleus Co-op](https://github.com/SplitScreen-Me/splitscreenme-nucleus) does the hard part: it opens a game several times,
  gives each copy one controller, and puts the windows side by side. RX360 does everything people see.
- **Nobody sees Nucleus or its website.** RX360 gets it, sets it up, starts it and closes it.
- **This corrects the last plan**, which said we had to wait for a change in Nucleus. Its engine is a library apart from its
  window. A small starter program of our own can use it directly. That is read from its code, and has to be proven first.
- **Only your own games.** RX360 looks through the library it already shows and marks the covers that can be split. Nobody sees a
  list of every game there is.
- **No hand-picked games.** A script reads what Nucleus can do and finds **437 games** today. RX360 then tries the ones somebody owns
  by itself, on their PC, and remembers what worked.
- **Valheim is the first test of the machinery**, not a special case.
- **What stays outside RX360:** one question from Windows for each game, perhaps a virus warning, and the menus of the game itself.

## What it takes today, and with RX360

| Today, with Nucleus alone | With RX360 |
|---|---|
| Find its website, download, unpack into a folder it accepts | *Set it up* |
| Browse a website inside Nucleus for the right script, called a handler | Nothing. Your covers show which games can |
| Point to the game's program file | Nothing. RX360 knows where the game is |
| Drag controller pictures onto a drawing of the screen, with a mouse | Everyone presses A |
| Fill in options, press Play | Nothing. Good choices are made already |
| Read a wall of text about how to find each other in the game | The few sentences that matter |
| Close with Ctrl+Q | *Close for Everyone* in the Guide |

| | Presses |
|---|---|
| First game ever | X, *Split Screen*, *Set it up*, Yes to Windows, A for each player, Start, A |
| Every time after | X, *Split Screen*, A for each player, Start |

## Step by step

### 1. Finding a game

**A mark on the cover:** a screen split in half, bottom left. The store's mark is opposite, bottom right.

![The mark on covers](img/split/mark.jpg)

![My Games](img/split/covers.jpg)

*Show me* in My Games gets one more choice, **Split screen**. It is there only if at least one game can. A tile *Split Screen* can
be put on the home screen and opens the same view.

![Only games that can](img/split/only.jpg)

X on a game with the mark shows *Split Screen*, right under *Play Now*.

![Split Screen under X](img/split/row.jpg)

| Corner of a cover | Shows |
|---|---|
| Bottom left | Can be split. Same mark as beside *Split Screen* under X |
| Bottom right | Where it is from. **Covers do not have this yet**: today only the card of a Steam account has Steam's mark |
| Top left | *Running*. It is at the bottom left today and moves up to make room |
| Top right | Pinned, as now |

The mark is **dark when a game should work** and **in the colour of the theme when it has worked on this PC**. How RX360 knows both is
under [Finding out what works](#finding-out-what-works).

### 2. Setting it up, once

![Set up split screen?](img/split/first.jpg)

*What does it change?* opens a page inside RX360, in plain words:

- Nucleus puts its own code into the copies while they run. The game you own is not changed, only linked to.
- For some games it takes the place of Steam, so that one bought game can be open twice. Achievements do not count then.
- It is for people in the same room. Never use it to play against strangers, as that can get an account banned.
- It lives in a folder of its own on drive C, because it does not work inside your user folder. *Remove split screen* deletes it.

Then one page shows where things are. All of it goes by itself, except for the green row.

![Setting up](img/split/setup.jpg)

This is the one place where a controller is not enough. **Say it before it happens, and say what to choose.** RX360 keeps what was
made, so Windows asks again only for a new game, or after a game was updated.

Some games have a question of their own. They come one at a time, before the players join, and only for games that need them. Each is
asked once. After that RX360 does the same again by itself.

![Close Steam first?](img/split/steam.jpg)

![Bring your worlds?](img/split/saves.jpg)

### 3. Who is playing

![Who is playing?](img/split/join.jpg)

Whoever presses A has a card. If somebody has a profile in RX360, left and right on their own controller choose it; otherwise
they are *Guest*. X changes the layout, and the picture shows it. Three or four players get a quarter of the screen each.

### 4. How to meet in the game

This is where people get stuck, and no program can do it for them: both copies stand in the main menu and do not know each other.

![How to meet in Valheim](img/split/meet.jpg)

That is for games RX360 has steps of its own for. **All others show what the handler's maker wrote**, with everything about mice,
keyboards and Nucleus taken out by the script:

![From their notes](img/split/notes.jpg)

Of the 441 handlers, 299 have such a text. For the other 142 RX360 says "One of you starts a game for several players, and the others
join it", which is what nearly all of them come down to. These texts are in English only. RX360 never presses buttons in the game.

### 5. Opening

![Opening](img/split/opening.jpg)

Some games must not open the second copy too early. Nucleus then shows a box that wants a mouse. The starter takes its words, and
RX360 asks with a button instead. This is what lets 79 more games in:

![Wait, then open the next](img/split/wait.jpg)

The opening screen covers the windows that jump around meanwhile. It takes as long as it takes: Nucleus waits 30 seconds between copies of
Valheim and of PEAK.

### 6. Playing

![Playing](img/split/playing.jpg)

The names go after a few seconds. The Guide button works for every player and has the four things that matter:

![The Guide](img/split/guide.jpg)

*Close for Everyone* closes the copies, lets Nucleus tidy up, and brings the dashboard back. If the PC lost power in the middle,
RX360 tidies up at the next start, before anything else.

## When something goes wrong

![Mara's controller is gone](img/split/left.jpg)

![Windows took a file away](img/split/virus.jpg)

*Show me how to allow it* lists the presses in Windows Security and opens it. RX360 never allows anything there itself, and never
says to turn protection off. Doing without is a good answer too, so it comes first.

| What happened | What is said | Answers |
|---|---|---|
| Only one controller is on | "Turn on a second controller" on its empty card | |
| "No" to Windows | "Windows did not allow it, so Valheim cannot be open twice" | Ask again / Not now |
| One copy closed or crashed | "Mara's game stopped" | Start again for everyone / Go on without |
| A copy does not open in time | "Valheim did not open twice" | Try again / What to check / Not now |
| The game is open already | "Valheim is still open" | Close it / Leave it open |
| The game was never started | "Start Valheim once by yourself first, so that it can make its files" | Start it now / Not now |
| Steam Input is in the way | "Two controllers move the same player?" with three steps for Steam | |
| The PC is too weak | "Two copies of this game need a lot of memory. It may be slow." | Play / Not now |

## Finding out what works

Four steps. The first two need nobody, the third needs only the PC to be on, and the fourth is playing.

| | Who does it | Answers | When |
|---|---|---|---|
| 1. **Read** | A script, for everybody | Which games *can* be split, and what each one needs | Every day |
| 2. **Scan** | RX360 | Which of those are on this PC | Whenever the library is read |
| 3. **Try** | RX360 | Which of those *open* in split screen here | Once for each game, all in one go if wanted |
| 4. **Play** | The players | Which are good | By itself |

### 1. Read: every handler, every day

[split-games.py](split-games.py) does this today. It reads all handlers on the hub as text, runs none of them, and writes
[split-games.tsv](split-games.tsv), one line for each game. You can look up your own games there. On 1 January 2027:

| | Handlers |
|---|---|
| On the hub | 600 |
| No controllers | 53 |
| Removes copy protection | 43 |
| Needs a mod that somebody has to get first | 37 |
| Needs a mouse or keyboard | 34 |
| Administrator, or other Windows accounts | 11 |
| Has to do with anti-cheat | 9 |
| Fetches something by itself | 1 |
| **Left: can be offered** (some others have several reasons) | **441**, for 437 games |

Of the 441, 419 have Steam's number, 325 use a stand-in for Steam, 166 have choices, 79 ask in between, 49 bring programs, 19 want
Steam open and 17 want it closed. RX360 handles each of these **as a kind, not as a game**: once it can answer the box in between for
one game, it can for all 79.

**How good is it?** I read the notes of 30 of them, picked at random. 27 looked right. Three need more than RX360 would do: *Mirage* wants files
of its server, *Super Mario 64* an emulator, and *Titanfall 2* the EA app signed in. So about one in ten is wrong, and step 3 finds most of those.

**Many are old.** 313 of the 441 were last changed before 2023, and games have been updated since. Nobody can tell from reading which
of them still work, so the mark says *should* until step 3 has looked. **Expect some of them to fail.**

It errs the other way too: *Halo: The Master Chief Collection* is left out because its notes have a word about anti-cheat.
A short list of corrections by hand goes on top.

**Every day, for everybody.** The same script runs on GitHub and puts its list online when something changed. RX360 fetches the whole
list with its own check for updates. So a game that Nucleus learns today has its mark tomorrow, without a new RX360.

### 2. Scan: the games on this PC

- Nothing to press. A game that was just installed has its mark.
- Games from Steam are matched by Steam's number, so names cannot be mixed up. Others are matched by their program file.
- **It happens on the PC.** RX360 fetches the same list for everybody, and the names of someone's games are not sent anywhere.
- **Games with split screen of their own get the mark too.** Steam says which ones have it, in an answer RX360 already asks for and
  only has to read further. They need no Nucleus: X says "Has its own. Start it, then press Start on the second controller."
  If a game can do both, its own comes first.

### 3. Try: RX360 checks by itself

![Check your games?](img/split/checkask.jpg)

![Check my games](img/split/check.jpg)

For each game RX360 opens two copies, looks, and closes them. No one has to sit there. It looks for what a program can see:

| Looks at | Fails if |
|---|---|
| Windows | There are not two, or one is not in its half, after the time the handler needs and a minute more |
| Picture | One side is one single colour |
| Life | One closes or stops answering within half a minute |
| Controllers | The part that gives each copy its own controller is not in both |
| Boxes | Windows or Nucleus shows one that RX360 does not know. Its words are kept for *What to check* |

- **Two games or twenty:** *Check all* does one after the other and can be stopped. It leaves out games that need Steam open, as
  Steam would say you are playing.
- **Or never:** *Only when I play one* does the same check as part of the first start.
- **One question from Windows for all**, if it works as it reads: a helper with permission makes the links for every game at once. **To test.**
- **Updates:** if the game or its handler is newer than the last check, the mark goes dark again and the next start checks again.
- If a game did not work, its mark goes, X still has *Split Screen*, and it says what happened:

![It did not open twice](img/split/failed.jpg)

**What this cannot see:** whether the controllers go to the right side, and whether the players can meet. That takes people.

### 4. Play: the last word

When the first two copies are open, each player presses A, and RX360 asks once: "Did only your own side move?" After that it asks
nothing. Ten minutes with every copy open counts as *works*. If everybody closes it after two minutes, twice, RX360 asks what was wrong.

Results stay on the PC. Sharing them, so that one person's check helps the next, would be much better for everybody, but needs a place to
send them and a clear yes from the user. Not at first.

### What stays out

- **A game nobody made a handler for.** There is no general way: nearly every game refuses to be open twice in a way of its own. No
  handler means no mark, until there is one.
- **Anything that gets around anti-cheat or removes copy protection.** A stand-in for Steam is fine, goes only into the copies and is
  no work for the user.
- **A handler is a program.** Reading it as text shows what it says it does, not that it is harmless. RX360 relies on the
  hub, where each of the 600 is marked as verified, and fetches exactly the version that was read.

## What to test

Not every game, but **every kind once**. If one of a kind works, the rest of it goes the same way.

| Kind | Games | Try it with |
|---|---|---|
| Steam closed, stand-in, choices | 17 | **Valheim** |
| Stand-in, nothing else | Most | Don't Starve Together, or any other you have |
| Brings programs | 49 | PEAK |
| Asks in between | 79 | Deep Rock Galactic |
| Steam open | 19 | One you have |
| Not from Steam | | One from Epic or GOG |
| Split screen of its own | | One you have |

**What is known about Valheim**, from its handler: it is made for controllers, wants Steam closed, and starts with new characters and
worlds. One player starts a world with *Start Server* on and *Crossplay* off, and the others find it in the list. To find out: whether it asks for
a password, which has to be written with a controller, and whether the worlds are on the PC, so that *Copy mine* can be offered.

**PEAK** is less certain. The hub says keyboard and mouse only, though its handler has the part for controllers. It also opens
a small server, so Windows may ask about its firewall. It is a good test of whether the check finds such things by itself.

## Keeping it simple

- **No word of theirs.** Not handler, instance, hook, symlink or input lock.
- **No options.** A handler's choices get its first answer, as in Nucleus, unless the corrections say otherwise. Only layout is left to
  the players.
- **Controllers only, at first.** Keyboard and mouse beside a controller need a key to lock them, which is one more thing to
  explain. Later.
- **One screen, four players.** Nucleus can do more; a living room rarely does.
- **Settings has one page**, *Split screen*: *Check my games*, *Layout*, *Show how to meet*, *Games with their own copies* (with their size),
  *Remove split screen*. No update row: RX360 brings the version it was checked with.

## How it is built

**The starter.** A small C# program, `rx360-split.exe`, in Nucleus' folder. It has to be there, as Nucleus looks for its files beside
the program that was started. RX360 gives it a file with the game, the handler, the players, their controllers and places. It
answers in lines: `opening 2`, `ready`, `stopped 1`, `closed`, `failed <why>`. "Close" goes the other way.

| Needed | In Nucleus' code |
|---|---|
| Load the handler and the game | `GameManager.AddScript`, `UserGameInfo.InitializeDefault` |
| Players and places | `PlayerInfo` and `UserScreen`. `GamepadId` is XInput's number, which RX360 knows |
| Start | `GameProfile.InitializeHandlerStartup()`: public, and all its Play button does besides changing its window |
| Know when it is ready | `GenericGameHandler.Play()` returns; until then, count the copies |
| Close | `GenericGameHandler.End(false)` closes all and tidies up |
| No question from Windows each time | `KeepSymLink` for the game. The links are made by `StartGame.exe` as administrator |
| Names | `Nickname`. Many handlers keep saved games in a folder by that name, so give each person one that never changes, even if they are renamed here |

**What is not proven:** `GameProfile` talks to Nucleus' setup screen in places, and messages go through `Globals.MainOSD`, which its
window makes. The starter has to provide both, unseen.

**If that fails**, in this order:

1. The starter opens Nucleus' own window out of sight, calls `LoadGameProfile`, and lets its *AutoPlay* do the rest.
2. Ask Nucleus' makers to accept a profile number after the game's ID on the command line. It takes only the ID today. The rest is
   there. Offer this in any case, as it is better for everybody.

**Other parts**

- **Fixed versions.** The starter uses Nucleus from inside, so it fits one version. RX360 gets that one, never "the newest". Handlers are
  different: the daily list names the version that was read, with its SHA-256, and RX360 takes exactly that one.
- **The list** is built by a daily job on GitHub and kept outside `main`, as every push there becomes a release. If the hub cannot be
  reached, the last list stays.
- **The check** is the starter with one more order, `check`, and the same answers. RX360 keeps game version, handler version, result and
  reason for each game.
- **Own split screen:** `IStoreBrowseService/GetItems`, which `art.rs` already asks, answers with `categories`. 24 is shared or split
  screen, 37 and 39 are against each other and together, 28 is full controller support. Checked live with Cuphead and Portal 2, which
  have it, and Valheim, PEAK and Terraria, which do not.
- **The mark** is one field on a game, filled in where the library is put together (`library.rs`, `stores.rs`), drawn in `cover()` in
  `screens.rs`, and one more `Show` in `shelf.rs`. It can be built and tested without Nucleus.
- **Handlers** come from `hub.splitscreen.me/cdn/storage/packages/...`. This is not documented. Ask its makers before RX360 uses it
  for everybody, and do not put handlers into RX360 without the leave of those who wrote them.
- **Where:** a folder such as `C:\RX360 Split Screen`. Nucleus warns about Program Files and C:\Users, and does not work on exFAT.
- **Missing parts of Windows:** .NET Framework 4.7.2 and both Visual C++ packages. Use the question RX360 has for Xenia.
- **Boxes:** Nucleus has about a dozen fixed ones, such as "Press OK when ready to launch instance 2". The starter knows them, gives RX360
  our words for them, and presses OK when somebody presses A. For one it does not know, the launch screen steps aside.
- **Copies of saved games** before the first start, as for Xenia.
- **RX360 while it runs:** controllers must not reach the dashboard. `recall.rs` takes several windows of one game as one. The copies
  stay on top of others, so **to test:** that the launch screen and the Guide can be above them.

**Licence.** Nucleus is GPL-3, and so must the starter be: a folder and licence of its own, its source published, a separate program
that RX360 talks to through files. RX360 stays MIT. Name it in THIRD-PARTY.md and in "Is it safe?" in the README.

**What to be honest about.** Makers of games may not like a stand-in for Steam, even among friends in one room. RX360 only offers
games that are installed, and leaves out what removes copy protection. Virus scanners flag Nucleus, and RX360 was itself blocked in
version 0.6.1. So nothing of Nucleus is ever in RX360's own download; it is fetched only after *Set it up*.

## Order

| | What | Done when |
|---|---|---|
| 1 | **Proof.** Only the starter, no screens | Valheim opens twice on a real PC, one controller each, and closes cleanly. If not: the two other ways |
| 2 | **The check**, still without screens | It gives the right answer for one game of each kind, and for one that is known to fail |
| 3 | **List and marks**: the daily job, the scan, the corner of the cover, *Show me: Split screen* | Your own library shows what can be split, with nothing typed in by hand |
| 4 | The whole way: set up, join, meet, open, Guide, close | Somebody who has never heard of Nucleus plays with nothing but the screen to help them |
| 5 | *Check my games*, and what goes wrong | Twenty games checked in one go. Every failure ends in a sentence and a choice |

Step 1 decides everything, and is small. It needs a Windows PC with two controllers, which only you have. Marks could come
first, but would then point to something that may not work.

## Decided

- **Any game that can**, not a chosen few. Found by reading, scanning and trying.
- **Stand-ins for Steam:** fine, as long as it is no work for the user.
- **Marks on your own library**, no list of everything.
- **Valheim** is the first game to test with.

## Sources

[Nucleus Co-op's code](https://github.com/SplitScreen-Me/splitscreenme-nucleus) (GameProfile.cs, GenericGameHandler.cs, StartGameUtil.cs,
MainForm.cs, StartChecks.cs), read on this day. All 600 handlers on the hub, read as text by
[split-games.py](split-games.py) and never run.
[ESET on Nucleus](https://forum.eset.com/topic/41250-nucleus-co-op-false-positive-and-efi-variations).
