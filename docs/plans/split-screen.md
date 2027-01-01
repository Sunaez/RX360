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
- **A person has read or played every game that gets a mark.** The hub has 600, and many of those stop for a mouse.
- **Valheim and PEAK come first**, as they are there to test with.
- **What stays outside RX360:** one question from Windows for each game, perhaps a virus warning, and the menus of the game itself.

## What it takes today, and with RX360

| Today, with Nucleus alone | With RX360 |
|---|---|
| Find its website, download, unpack into a folder it accepts | *Set it up* |
| Browse a website inside Nucleus for the right script, called a handler | Nothing. Your covers show which games can |
| Point to the game's program file | Nothing. RX360 knows where the game is |
| Drag controller pictures onto a drawing of the screen, with a mouse | Everyone presses A |
| Fill in options, press Play | Nothing. Good choices are made already |
| Read a wall of text about how to find each other in the game | Three short steps for each player |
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

**How RX360 knows.** It comes with a small list of games that can be split, and compares it with the library it has already found.

- Nothing to press, and no second scan. It happens whenever the library is read, so a game that was just installed has its mark.
- Games from Steam are matched by Steam's number, so names cannot be mixed up. Of the 80 handlers that were read, 73 have that number.
- Games from Epic, GOG, EA or added by hand are matched by their program file and the folder beside it.
- It all happens on the PC. The list of someone's games is not sent anywhere.
- New games come to the list with updates of RX360.
- No mark means it is not known to work. X says nothing about it either.

### 2. Setting it up, once

![Set up split screen?](img/split/first.jpg)

*What does it change?* opens a page inside RX360, in plain words:

- Nucleus puts its own code into the copies while they run. The game you own is not changed, only linked to.
- For some games it takes the place of Steam, so that one bought game can be open twice. Achievements do not count then.
- It is for people in the same room. Never use it to play against strangers, as that can get an account banned.
- It lives in a folder of its own on drive C, because it does not work inside your user folder. *Remove split screen* deletes it.

Then one page shows where things are. All of it goes by itself, except for the green row.

![Setting up](img/split/setup.jpg)

Some games have a question of their own. They come one at a time, before the players join, and only for games that need them. Each is
asked once. After that RX360 does the same again by itself.

![Close Steam first?](img/split/steam.jpg)

![Bring your worlds?](img/split/saves.jpg)

This is the one place where a controller is not enough. **Say it before it happens, and say what to choose.** RX360 keeps what was
made, so Windows asks again only for a new game, or after a game was updated.

### 3. Who is playing

![Who is playing?](img/split/join.jpg)

Whoever presses A has a card. If somebody has a profile in RX360, left and right on their own controller choose it; otherwise
they are *Guest*. X changes the layout, and the picture shows it. Three or four players get a quarter of the screen each.

### 4. How to meet in the game

This is where people get stuck, and no program can do it for them: both copies stand in the main menu and do not know each other.

![How to meet in Valheim](img/split/meet.jpg)

![How to meet in PEAK](img/split/meet-peak.jpg)

The steps are written by us for each checked game, after trying them. RX360 never presses buttons in the game.

### 5. Opening

![Opening](img/split/opening.jpg)

This covers the windows that jump around meanwhile. It takes as long as it takes: Nucleus waits 30 seconds between copies of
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

## Which games

Reading the settings of the 80 most downloaded handlers that work with controllers:

- **22** stop and wait for a click between the copies.
- **24** seem to run other programs or scripts first.
- **38** ask for nothing, need no other programs and no administrator. Of these, one removes copy protection.
- **Even that is not enough.** The one for *Content Warning* passed all of this, and its notes then say that it uses a bypass and
  opens a website. A person has to read each one.

**A stand-in for Steam is fine.** So that one bought game can be open twice, many handlers put another file in the place of Steam's.
45 of the 80 use the one that comes with Nucleus; a few bring their own. RX360 puts it in by itself, so it is no extra work for anybody.
It goes only into the copies, never into the game you own.

So there are three kinds:

| | Mark | Condition |
|---|---|---|
| **Checked** | Yes | Played with RX360 on a real PC. Steps to meet written. Handler version fixed |
| **Read** | Yes, and it asks first | A person read the handler and found nothing wrong, but has not played it. Programs it brings are named in the list |
| **All others** | No | Among them anything that gets around anti-cheat or removes copy protection, needs Windows accounts, or needs a mouse |

![Not checked yet](img/split/unchecked.jpg)

## The first two

Both are on the PC that will be used for testing. This is what their handlers say and do, read on this day. Nothing was run.

| | Valheim | PEAK |
|---|---|---|
| Players | Up to 10, so 4 here | 4 |
| Handler | Version 27, April 2026 | Version 11, November 2026 |
| **Controllers** | **Yes** | **Not certain.** The hub says keyboard and mouse only. Its script does have the part for controllers, and the game itself supports them fully |
| Steam | Has to be closed first. RX360 asks, closes it, and opens it again afterwards | Nothing said. Its stand-in comes with the handler |
| Brings its own programs | Three files for the copies | A small server, `luxon.exe`, that joins the copies. Its window opens first, and Nucleus closes it at the end |
| Questions it has | Vulkan or not. RX360 answers *No* | DirectX 11 or 12. RX360 answers *11*, to be compared |
| Saved games | Starts with new characters and worlds. Offer to copy them over once | Starts with new progress. Offer the same, if it turns out to be possible |
| Meeting | One starts a world with *Start Server* on and *Crossplay* off; others find it in the list | One hosts and uses the invite kiosk; the others join by themselves |

**To find out with Valheim**

- Does it ask for a password for the world? If so, it has to be written with a controller, in both copies.
- Where are the worlds: on the PC, or in Steam's cloud? That decides whether *Copy mine* can be offered.
- Does closing Steam get in the way of what RX360 takes from Steam, such as achievements and friends?

**To find out with PEAK**

- Do two controllers work, one for each copy? **If not, PEAK gets no mark** until they do.
- Does Windows ask about its firewall, because of the small server? If so, say it beforehand, like the other question from Windows.
- Can the window of that server be kept out of sight?
- The handler is changed often. After an update of the game it may stop working until there is a new one.

**Valheim is tried first**, as its handler is made for controllers. PEAK is second.

## After that

What to do in the game is from the handlers' own notes and still has to be tried.

| Game | Players | Meeting | Look out for |
|---|---|---|---|
| **Don't Starve Together** | 6 | Everyone *Play Offline*. One hosts a local game, others *Browse Games* | Nothing known |
| Terraria | 8 | One hosts without Steam, others *Join via IP*, `localhost` | Writing with a controller; Steam Input off |
| Remnant: From the Ashes | 4 | One starts a public game, others *Quickplay* | Heavy for three or four |
| Borderlands GOTY Enhanced | 4 | One starts a public game, others *Quick Play* | Has split screen of its own: say so first |
| Green Hell | 4 | One starts a public game, others join | Controller has to be turned on in its settings |
| Human: Fall Flat | 4 | One hosts online, others join | Two can play without Nucleus: say so first |
| Deep Rock Galactic | 4 | One starts, friends only; others are asked to join | Needs a saved game first |
| RV There Yet? | 8 | One hosts, others use the join menu | Start it once first |
| Schedule I | 4 | *+* invites everybody | Side by side only; windowed once first |
| Lethal Company | 4 | One hosts a public game, others join | Windowed once first; leave the offered mods out |

"Say so first" is a rule: if a game can do it alone, RX360 says that instead of offering Nucleus.

## Keeping it simple

- **No word of theirs.** Not handler, instance, hook, symlink or input lock.
- **No options.** A handler's choices get the best answer in our list. Only layout is left to the players.
- **Controllers only, at first.** Keyboard and mouse beside a controller need a key to lock them, which is one more thing to
  explain. Later.
- **One screen, four players.** Nucleus can do more; a living room rarely does.
- **Settings has one page**, *Split screen*: *Layout*, *Show how to meet*, *Games with their own copies* (with their size),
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

- **Fixed versions.** The starter uses Nucleus from inside, so it fits one version. RX360 gets that one, never "the newest". The list
  has each game's Steam number and program file, and its handler's ID, version and SHA-256. If the hub has
  a newer one, the game goes back to *Not checked yet*.
- **The mark** is one field on a game, filled in where the library is put together (`library.rs`, `stores.rs`), drawn in `cover()` in
  `screens.rs`, and one more `Show` in `shelf.rs`. It can be built and tested without Nucleus.
- **Handlers** come from `hub.splitscreen.me/cdn/storage/packages/...`. This is not documented. Ask its makers before RX360 uses it
  for everybody, and do not put handlers into RX360 without the leave of those who wrote them.
- **Where:** a folder such as `C:\RX360 Split Screen`. Nucleus warns about Program Files and C:\Users, and does not work on exFAT.
- **Missing parts of Windows:** .NET Framework 4.7.2 and both Visual C++ packages. Use the question RX360 has for Xenia.
- **Pop-ups that slip through:** if a window of Nucleus opens, the launch screen steps aside and says "Nucleus asks something".
  Such a game is no longer *Checked*.
- **Copies of saved games** before the first start, as for Xenia.
- **RX360 while it runs:** controllers must not reach the dashboard. `recall.rs` takes several windows of one game as one. The copies
  stay on top of others, so **to test:** that the launch screen and the Guide can be above them.

**Licence.** Nucleus is GPL-3, and so must the starter be: a folder and licence of its own, its source published, a separate program
that RX360 talks to through files. RX360 stays MIT. Name it in THIRD-PARTY.md and in "Is it safe?" in the README.

**What to be honest about.** Makers of games may not like a stand-in for Steam, even among friends in one room. RX360 only offers games that are installed, and leaves out what removes copy
protection. Virus scanners flag Nucleus, and RX360 was itself blocked in version 0.6.1. So nothing of Nucleus is ever in RX360's own
download; it is fetched only after *Set it up*.

## Order

| | What | Done when |
|---|---|---|
| 1 | **Proof.** Only the starter, no screens | Valheim opens twice on a real PC, one controller each, and closes cleanly. Then PEAK. If not: the two other ways |
| 2 | **Marks**: the list, the corner of the cover, *Show me: Split screen* | Valheim has the mark and games that cannot be split have none |
| 3 | Valheim all the way: set up, join, meet, open, Guide, close | Somebody who has never heard of Nucleus plays with nothing but the screen to help them |
| 4 | What goes wrong: every row of the table above, tried on purpose | Each one ends in a sentence and a choice, not on the desktop |
| 5 | PEAK, then the others, beginning with games you own | Each played for half an hour by two people |
| 6 | Games that were read but not played | |

Step 1 decides everything, and is small. It needs a Windows PC with two controllers, which only you have. Marks could come
first, but would then point to something that may not work.

## Decided

- **First games:** Valheim and PEAK.
- **Stand-ins for Steam:** fine, as long as it is no work for the user.
- **Finding games:** marks on your own library, no list of everything.

## To decide

- **Read but not played:** these get the mark too, and ask first. The other way is to mark only what was played, which is safer but
  starts with two games.

## Sources

[Nucleus Co-op's code](https://github.com/SplitScreen-Me/splitscreenme-nucleus) (GameProfile.cs, GenericGameHandler.cs, StartGameUtil.cs,
MainForm.cs, StartChecks.cs), read on this day. The hub's list, and the 80 most downloaded handlers for controllers, read as text and
never run. The counts come from a search through their settings and may be off by a few.
[ESET on Nucleus](https://forum.eset.com/topic/41250-nucleus-co-op-false-positive-and-efi-variations).
