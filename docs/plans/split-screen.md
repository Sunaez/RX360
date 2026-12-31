# Plan: split screen for games that have none

Two to four people, one PC, one screen, from RX360 with controllers. Written 31 December 2026.
**None of this is built yet.** The pictures are mock-ups, drawn by RX360's own screens.

## In short

- [Nucleus Co-op](https://github.com/SplitScreen-Me/splitscreenme-nucleus) does the hard part: it opens a game several times,
  gives each copy one controller, and puts the windows side by side. RX360 does everything people see.
- **Nobody sees Nucleus or its website.** RX360 gets it, sets it up, starts it and closes it.
- **This corrects the last plan**, which said we had to wait for a change in Nucleus. Its engine is a library apart from its
  window. A small starter program of our own can use it directly. That is read from its code, and has to be proven first.
- **RX360 offers games that were checked by hand**, not all 600 the hub has. Many of those stop for a mouse.
- **What stays outside RX360:** one question from Windows for each game, perhaps a virus warning, and the menus of the game itself.

## What it takes today, and with RX360

| Today, with Nucleus alone | With RX360 |
|---|---|
| Find its website, download, unpack into a folder it accepts | *Set it up* |
| Browse a website inside Nucleus for the right script, called a handler | Nothing. RX360 knows which of your games can |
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

X on a game shows *Split Screen*, only if it can.

![Split Screen under X](img/split/row.jpg)

A tile *Split Screen* on the Games page answers the other question, "what can we play together?".

![Games on this PC](img/split/games.jpg)

*More games that can* lists checked games that are not on this PC. It says what they are, and sells nothing.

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

### 3. Who is playing

![Who is playing?](img/split/join.jpg)

Whoever presses A has a card. If somebody has a profile in RX360, left and right on their own controller choose it; otherwise
they are *Guest*. X changes the layout, and the picture shows it. Three or four players get a quarter of the screen each.

### 4. How to meet in the game

This is where people get stuck, and no program can do it for them: both copies stand in the main menu and do not know each other.

![How to meet](img/split/meet.jpg)

The steps are written by us for each checked game, after trying them. RX360 never presses buttons in the game.

### 5. Opening

![Opening](img/split/opening.jpg)

This covers the windows that jump around meanwhile. It takes as long as it takes: Nucleus waits 25 seconds between copies of
Don't Starve Together, and 40 for Terraria.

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
| "No" to Windows | "Windows did not allow it, so Terraria cannot be open twice" | Ask again / Not now |
| One copy closed or crashed | "Mara's game stopped" | Start again for everyone / Go on without |
| A copy does not open in time | "Terraria did not open twice" | Try again / What to check / Not now |
| The game is open already | "Terraria is still open" | Close it / Leave it open |
| The game was never started | "Start Terraria once by yourself first, so that it can make its files" | Start it now / Not now |
| Steam Input is in the way | "Two controllers move the same player?" with three steps for Steam | |
| The PC is too weak | "Two copies of this game need a lot of memory. It may be slow." | Play / Not now |

## Which games

Reading the settings of the 80 most downloaded handlers that work with controllers:

- **22** stop and wait for a click between the copies.
- **24** seem to run other programs or scripts first.
- **38** ask for nothing, need no other programs and no administrator. Of these, one removes copy protection.
- **Even that is not enough.** The one for *Content Warning* passed all of this, and its notes then say that it uses a bypass and
  opens a website. A person has to read each one.

So there are three kinds:

| | Shown as | Condition |
|---|---|---|
| **Checked** | "Up to 4 players" | Played with RX360 on a real PC. Steps to meet written. Handler version fixed |
| **Read** | "Not checked yet" | A person read the handler and found nothing wrong, but has not played it |
| **All others** | Not shown | Among them anything that gets around copy protection or anti-cheat, needs Windows accounts, or brings its own programs |

![Not checked yet](img/split/unchecked.jpg)

**The first ten to try.** What to do in the game is from the handlers' own notes and still has to be tried.

| Game | Players | Meeting | Look out for |
|---|---|---|---|
| **Don't Starve Together** | 6 | Everyone *Play Offline*. One hosts a local game, others *Browse Games* | Nothing known. **The best first test** |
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
  has each handler's ID, version and SHA-256. If the hub has a newer one, the game goes back to *Not checked yet*.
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

**What to be honest about.** Of the 80, 45 use an emulator of Steam, so that one bought game can be open several times. Makers of games
may not like that, even among friends in one room. RX360 only offers games that are installed, and leaves out what removes copy
protection. Virus scanners flag Nucleus, and RX360 was itself blocked in version 0.6.1. So nothing of Nucleus is ever in RX360's own
download; it is fetched only after *Set it up*.

## Order

| | What | Done when |
|---|---|---|
| 1 | **Proof.** Only the starter, no screens | Don't Starve Together opens twice on a real PC, one controller each, and closes cleanly. If not: the two other ways |
| 2 | One game all the way: set up, join, meet, open, Guide, close | Somebody who has never heard of Nucleus plays with nothing but the screen to help them |
| 3 | What goes wrong: every row of the table above, tried on purpose | Each one ends in a sentence and a choice, not on the desktop |
| 4 | The first ten games | Each played for half an hour by two people |
| 5 | *Not checked yet*, and the list of games that can | |

Step 1 decides everything, and is small. It needs a Windows PC with two controllers, which only you have.

## To decide

1. **Windows PC:** can you try step 1 with two controllers? Which of the ten do you own?
2. **Games not checked yet:** show them with the warning, or leave them out? I would show those that somebody has read.
3. **Steam's emulator:** are you fine with RX360 offering games that need it, with what is said above?

## Sources

[Nucleus Co-op's code](https://github.com/SplitScreen-Me/splitscreenme-nucleus) (GameProfile.cs, GenericGameHandler.cs, StartGameUtil.cs,
MainForm.cs, StartChecks.cs), read on this day. The hub's list, and the 80 most downloaded handlers for controllers, read as text and
never run. The counts come from a search through their settings and may be off by a few.
[ESET on Nucleus](https://forum.eset.com/topic/41250-nucleus-co-op-false-positive-and-efi-variations).
