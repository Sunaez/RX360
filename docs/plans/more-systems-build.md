# How it is built: PS2, PS3, Switch, modded Minecraft and split screen

What the user sees is in [more-systems.md](more-systems.md), and that file decides. This one is about the code. Facts about other
projects were read from their source code and live services on 31 December 2026. What could not be checked is marked **To
test**. Nothing here has been built or run yet.

| | Difficulty | What decides it |
|---|---|---|
| Shared groundwork | Medium | Must not change how Xbox 360 games work |
| Modrinth | Easy; medium for finding new packs | The app can be told to start an instance by its ID |
| PS2 (PCSX2) | Medium | Good command line, names for 12,645 discs included |
| PS3 (RPCS3) | Medium to hard | Firmware, several ways games are stored, long first starts |
| Switch | Easy to start, hard to keep | Legal risk, and emulators that may vanish |
| Split screen (Nucleus Co-op) | Hard | Cannot be started from outside today |

## What "as seamless as Xenia" means

The bar, taken from what RX360 does for Xbox 360 games now. Each plan below is measured against it.

1. Add a folder; the games appear in My Games with the right names and pictures.
2. Press A. If the emulator is missing, one question gets it. The game that was waiting then starts by itself.
3. No window of the emulator is ever needed, and no mouse or keyboard.
4. The controller works at once, and the Guide opens over the game.
5. Everyone with a profile has saved games of their own.
6. Good settings per game are used without asking, and can be changed per game or for all.
7. The emulator is updated daily, after a backup, and one press goes back a version.
8. Close, Return to Game, Running and the dashboard coming back all work.
9. If a game stops early, RX360 says why, or offers safer settings.

## 0. Groundwork: one layer for all emulators

`src/xbox/` is about 5,900 lines with its tests. Copying it for each system would be a mistake. Much of it is not about the
Xbox at all.

**Take out of `src/xbox/` and share** (new folder `src/emu/`):

| Now | Becomes | Used by |
|---|---|---|
| `xenia.rs`: `latest`, `download`, `unpack`, `install`, `tidy`, `switch`, `go_back`, `wants` | `emu/get.rs`, given a repository, a file name and a check | all |
| `xenia.rs`: `back_up` | `emu/backup.rs`, given the folders to copy | all |
| `work.rs`: `wait`, `heed`, `stopped`, `play` | `emu/run.rs` | all |
| `title.rs`: `scan`, and `library.rs`: `look`, `before` | `emu/scan.rs`, given a reader for one file | PS2, PS3, Switch |
| `menu.rs`: `Stage`, asking for the emulator, the waiting game (`next`) | `emu/menu.rs` | all |

**Then make the places that name the Xbox general:**

- `Source::Xbox` gets siblings `Ps2`, `Ps3`, `Switch` and `Modrinth` in `library.rs`, with a label and a filter each in
  `shelf.rs`. Add `Source::emulated()`, and use it where `recall.rs`, `art.rs`, `play.rs` and `main.rs` compare with
  `Source::Xbox`.
- `recall::running` recognises a window by the name `xenia`. Use the program stored in `Launch::browser` for every
  emulator.
- `art::stem` gives each system its own file names, such as `ps2-SLUS-20062`.
- `achievements::Of` gets a variant only when a system has achievements to show.
- `people::Person` gets `consoles`, a map from system to profile. `xbox` stays as it is, so that old files still load.
- `pack.rs` (saving a profile to a file) and `report.rs` (what is in a report) go through all systems.

**Replace the fixed chain of questions with a list of needs.** Xenia needs a program and a profile. PS2 also needs a BIOS,
PS3 firmware. Each system lists its needs in order; `start` asks for the first one that is missing and goes on by itself. Each
need knows four things: is it met, where to look for it, what to ask, and what to do with the answer. A need that can be
fetched runs while the next one is asked about.

**New parts for the user's side:**

- **Folders that are found.** `Purpose::XboxFolders` lists them, with *Browse for a folder* last. Places: the game folders in the
  settings of PCSX2 and RPCS3, and folders called like a console or "roms", two levels deep on each fixed drive. In the
  background, with a limit on time.
- **One scan for all.** Each reader looks at a file's first bytes and says "mine" or not. ISO files are used by the PS2, the PS3
  and the Xbox 360, so the ending does not decide.
- **Watching Downloads.** Only once a game that needs the file was started, only for that one file, while RX360 is open.
  Known by content: a PS3 file starts with `SCEUF`, a PS2 BIOS is 4 to 8 MB and has `RESET` and `ROMVER` in its table. Wait
  until the size has stopped growing.
- **The line on the launch screen.** `Live::starting` gets an optional text, which `screens::starting` shows in place of "Starting".
  The screen may then open before there is a program to wait for.
- **Emulators that are installed.** PCSX2 keeps its data in `Documents\PCSX2` unless it is portable.

**Rules:** one emulated game at a time, as now. `xbox.json`, the folder `xenia` and all `xenia:` targets keep their names
and format. All present tests must pass without being changed; that is the proof that nothing moved.

**Also needed:** reading compressed ZIP files, as `pack.rs` only handles RX360's own. PCSX2 and RPCS3 come as 7z.
**To test:** that `sevenz-rust2` unpacks their archives, which may use other filters than Xenia's.

## 1. Modded Minecraft from Modrinth

**Use the Modrinth App. Do not write a Minecraft launcher.** A launcher of our own would have to sign in to Microsoft, which
needs Microsoft's approval for the app, and keep up with Java, Fabric, Forge, NeoForge and Quilt. The app does all that.

What makes this easy: the app understands `modrinth://launch/instance/{id}`. RX360 already starts Epic's games in just this
way. Desktop shortcuts for instances came with app version 0.15.0. **To test:** whether older versions know the link.

**Step 1: instances that are there already**

1. Find the app's folder. Its instances are in `profiles`, and its list is a SQLite file, `app.db`.
2. Read ID, name, icon, game version, loader and last played from `app.db`, only ever reading. Windows has SQLite built in
   (`winsqlite3.dll`), so no new dependency is needed. The app changes this file's layout between versions: if a column is
   missing, show no instances and log why; never guess.
3. List each as a game: target `modrinth://launch/instance/{id}`, `Source::Modrinth`, folder as its place.
4. **Recognise the window.** It belongs to `javaw.exe`, which is not in the instance's folder. Match it by the launch, like
   `recall::running` does for the first new program after a start, and by a window title that starts with "Minecraft".
5. Pictures: the instance's icon, and the gallery of its pack from Modrinth for the wide picture.

**Step 2: find and install packs from the couch**

1. *Add a game > Minecraft modpacks*: most downloaded, search and filter by category. The API is public and needs no key:
   `GET api.modrinth.com/v2/search` with `project_type:modpack`. It allows 300 requests a minute and asks for a User-Agent
   that names the project.
   Show packs with a version and loader that Controlify has: 1.19.4 and later for Fabric, 1.20.3 and later for NeoForge.
   Of the 100 most downloaded, 79 do, with version and loader looked at separately, so a few fewer in truth. A pack counts by all its versions, so choose the version to install to match.
2. A details page with description, pictures, game version and loader. **Get It** opens `modrinth://modpack/{id}`.
3. RX360 looks at `app.db` until the new instance is there, then says so. **To test:** how many clicks the app asks for. If
   it needs a mouse, this step falls short of the bar, and we ask Modrinth for a link that installs without questions.

**Step 3: controllers.** Minecraft for Java has no controller support. Without a mod, a game opens that the controller in
your hands cannot play. When an instance has no controller mod, offer once to add
[Controlify](https://modrinth.com/mod/controlify) in the version that fits, checked against the SHA-512 from Modrinth's API.
It is for Fabric and NeoForge only; for others, say that keyboard and mouse are needed. It needs YetAnotherConfigLib as well, and
Fabric API on Fabric. Take the list from the version's `dependencies`, and skip what the pack has. **To test:** that the app shows
files put into `mods` by others, and keeps them when the pack is updated.

**First time:** installing the app and signing in to Microsoft happen in their own windows. That is unavoidable and once only.

**Done when:** an instance made in the app is in My Games after a rescan, starts with A, is marked Running, can be closed
from the Guide, and the dashboard comes back afterwards.

## 2. PS2, with PCSX2

The best fit after Xenia. Its command line has all that is needed: `-batch`, `-nogui`, `-fullscreen`, `-datapath`,
`-logfile`, `-gamecfg` and the file.

1. **Get it** from the releases of `PCSX2/pcsx2` on GitHub, by the same path as Xenia. Pick stable releases only.
2. **BIOS.** PCSX2 needs one from the user's own console, and RX360 must not offer or link to any. Look for one
   first, then ask once, check its size and contents, and copy it to `pcsx2\bios`. PCSX2's guide to reading it from a console is
   `docs/setup/bios` on its site; that is the only link.
3. **No first-run wizard.** RX360 writes `PCSX2.ini` itself, with `SetupWizardIncomplete = false`, the BIOS folder and the
   controllers. PCSX2 throws the file away if its version number is not the one it expects, so take that from a file it made
   itself.
4. **Read the games.** ISO: `SYSTEM.CNF` on the disc names the serial, such as `SLUS-20062`. PCSX2 comes with
   `GameIndex.yaml`, with names for 12,645 serials; use `name-en` where there is one. CHD, CSO and others: go by the file
   name at first. `on_disc` in `title.rs` shows how to read a disc, but the Xbox's format is another one.
5. **Pictures.** By title, from SteamGridDB as for games without Steam. This needs the user's key. Without it, show the plain
   tile with the title.
6. **One person, one set of saves.** Give each person a `-datapath` of their own with their memory cards, all pointing at the
   one BIOS folder. No profile has to be made.
7. **Controllers.** Write up to four into the settings, in the order of the Guide's controller numbers.
8. **Settings.** PCSX2 has fixes for single games built in and uses them itself, so no wiki is needed. Offer: resolution,
   widescreen patches, V-Sync, DirectX/Vulkan. Pass those for one game with `-gamecfg`.
9. **When it fails:** read the log given with `-logfile`. "Safer" means the software renderer.

Later: achievements from RetroAchievements, which PCSX2 supports and which need an account there.

**Done when:** all nine points of the bar hold for an ISO, with nothing asked but the emulator and the BIOS.

## 3. PS3, with RPCS3

More work than the PS2, mostly because of firmware, the ways games are stored, and long first starts.

1. **Get it** from `update.rpcs3.net`, which answers with address, size and SHA-256. Only accept addresses under
   `github.com/RPCS3/`, as RPCS3 does itself. There are builds almost daily: look weekly, not daily, or the version to go
   back to is always yesterday's.
2. **Its own folder.** The environment variable `RPCS3_CONFIG_DIR` puts everything in `rpcs3\data`. `platform::run` has to
   learn to pass variables.
3. **Firmware.** The user downloads `PS3UPDAT.PUP` from Sony's site; RX360 opens that page and watches Downloads.
   Install it with `--headless --installfw <file>`. It must be headless: otherwise RPCS3 asks with a window of its own, and
   `--no-gui` refuses to install at all.
4. **Read the games.** Folders with `PS3_GAME\PARAM.SFO`, a simple format, give title, ID and kind. `ICON0.PNG` and
   `PIC1.PNG` beside it are pictures that need no download. Games installed from packages are in `dev_hdd0\game`.
   **To test:** ISO files. Installing packages (`--installpkg`) comes later, as they also need licence files.
5. **Start** with `--no-gui --fullscreen --user-id <id>` and the path.
6. **Profiles.** A person is an eight-digit number and a folder under `dev_hdd0\home`, with the name in `localusername`.
   That is far simpler than the Xbox's file.
7. **Controllers.** Write the input file for XInput. Leave the PS button free, so that it does not fight RX360's Guide.
8. **Settings.** RPCS3 has what A1eNaz's list is for Xenia: a database with a configuration for single games, at
   `api.rpcs3.net/config/?api=v1`. Fetch and keep it like the wiki pages, lay the user's choices over it, and pass the result
   with `--config`.
9. **Say what to expect.** RPCS3's list has 6,811 entries, of which 5,165 are Playable and 1,421 Ingame. Show this under X,
   and ask before starting one that is known not to work.
10. **Slow first start.** RPCS3 compiles a game the first time, which can take many minutes. The launch screen gives up after
    150 seconds (`PATIENCE` in `play.rs`). For the PS3 it must stay as long as the program runs, and say that the first time
    takes long.

Later: trophies, next to achievements.

**Done when:** all nine points hold for a game in a folder, with nothing asked but the emulator and the firmware.

## 4. Nintendo Switch

Technically the smallest of the emulators. The risk is legal, and it would be yours as the publisher of RX360. This is not
legal advice; ask someone who can give it before building more than what is below.

- Nintendo's case against Yuzu ended in a settlement of 2.4 million dollars, on the argument that it is made to get around
  protection. In 2026 Nintendo had many Switch emulators taken off GitHub, Eden among those named.
- RX360 is published on GitHub, where one notice could take all of it down, with the updates for everybody.
- Eden now publishes on a server of its own. Its newest stable release there was 0.2.1, of 1 June 2026.

**So: work with one the user has set up already, and nothing more.** RX360 does not download it, link to it, name where to
get it, or ask for, read or look for keys and firmware. That fails point 2 of the bar, and it should.

1. *Use my own program*, asked at the first game or in Settings: choose the program. That is `Use my own Xenia` as it is now.
2. Folders with NSP and XCI files. What is inside is encrypted, so go by the file name, and by the title ID if it is in
   the name.
3. Start with `-f -u <number> -g <file>`. The number is the person's place in the emulator's own list of users; let them
   choose it once.
4. Controllers, settings and updates stay the emulator's business.
5. Describe an emulator by its program name and its arguments, in one table. If Eden disappears, another is one line.

**Done when:** with an emulator that already plays a game by itself, that game is in My Games and points 1, 4, 5 and 8 hold.

## 5. Split screen with Nucleus Co-op

**What it does.** Nucleus starts a game several times, gives each copy one controller, connects them as if on a network, and
arranges the windows. It does not add multiplayer: the game must have online or LAN play already. A script, a handler, says
how for each game. The hub's feed returned 600 of them, and 542 work with controllers. The one for Minecraft has been
downloaded 548,663 times and allows 16 players.

**The blocker.** RX360 cannot start a session. Nucleus reads one argument, the ID of a game, and only *selects* that game. A
person then has to place the controllers and press Play in its window, with a mouse. All else can be built, but as long as
this is so it will not feel like Xenia.

| Way round it | Judgement |
|---|---|
| **Ask for it upstream**: a pull request that adds "start this game with this saved profile" | **Best.** Small, useful to others, no copy to look after. Up to them |
| Our own fork | Works without them, but it is a C# program under GPL-3 to maintain. It would have to stay a separate program with its source published; RX360 itself stays MIT |
| Move the mouse for the user | No. Breaks with each version, and README promises RX360 makes up no key presses |
| Write our own | No, not in general: 600 games depend on Nucleus' tricks |

**Which games show the row.** Match handlers by title, and only certain matches. The feed is
`hub.splitscreen.me/api/v1/allhandlers`, which is not documented: ask its makers whether we may use it, and keep a copy for a
day.

**Step 1: the upstream change.** Propose it before writing it. Nothing is shown to users until it is in a release.

**Step 2: the screen.** Each player presses A to join, `input.rs` already telling controllers apart. Choose
the layout, press Y. RX360 writes the profile and starts Nucleus hidden behind the launch screen. The names of the players
come from RX360's profiles.

**Step 3: windows.** `recall.rs` takes several windows of one game as one entry already. Closing has to go through Nucleus, so
that it can undo what it changed. The Guide opens over all of them.

**Before offering it to anybody, know that:**

- Nucleus puts code into games and replaces Steam's library with an emulator. Antivirus programs flag it, and its release page
  tells people to allow it in Defender. RX360 was itself blocked in version 0.6.1. So do not download it for the user at
  first, never touch Defender's settings, and never tell anyone to turn it off.
- With anti-cheat this can lead to a ban. Keep a list of games where it is never offered, and warn once for the others.
- Each player is a whole copy of the game, so memory and graphics card must carry it that many times.
- Windows gives XInput four controllers.

**Minecraft in split screen.** Try Nucleus' own handler first. **To test:** whether it can use a Modrinth instance. If not,
Prism Launcher can start instances by command with a name for each player (`--launch`, `--offline`), as long as one account
that owns the game is signed in. RX360 would then only place the windows. Each player still needs a controller mod.

**Consoles in split screen.** PS2, PS3 and Xbox 360 games with split screen of their own need nothing from Nucleus. Giving all
controllers to the emulator is enough.

## What each step also needs

- **Words** for all new menus in `assets/languages.tsv`.
- **README**: what is downloaded, from whom, and that RX360 has no games, BIOS, firmware or keys. "Is it safe?" names Xenia as
  the only program it gets.
- **THIRD-PARTY.md**: PCSX2, RPCS3 (GPL) and what comes from Modrinth.
- **Tests** like Xenia's: a pretend server, small made-up files for each format, damaged ones too, and one ignored test that
  gets the real thing.
- **Trying it on a real Windows PC** with games, a graphics card and several controllers. Automatic tests cannot show that a
  game runs. This is the part only a person can do.

Each part should be a pull request of its own, as every push to `main` becomes a release. Groundwork goes first and alone.

## Sources

Read as source code: [PCSX2](https://github.com/PCSX2/pcsx2/blob/master/pcsx2-qt/QtHost.cpp),
[RPCS3](https://github.com/RPCS3/rpcs3/blob/master/rpcs3/rpcs3.cpp),
[Modrinth App](https://github.com/modrinth/code/blob/main/packages/app-lib/src/api/handler.rs),
[Prism Launcher](https://github.com/PrismLauncher/PrismLauncher/blob/develop/launcher/Application.cpp),
[Nucleus Co-op](https://github.com/SplitScreen-Me/splitscreenme-nucleus/blob/master/Master/NucleusCoopTool/Forms/MainForm.cs),
[Eden's command line](https://github.com/eden-emulator/mirror/blob/master/docs/user/CommandLine.md).

Asked live: Modrinth's search and Controlify's versions, RPCS3's update and compatibility lists, the Nucleus hub, Eden's releases.

Pages: [Modrinth App 0.15.0](https://modrinth.com/news/changelog/app/0.15.0),
[Modrinth API](https://docs.modrinth.com/api/),
[Microsoft sign-in for launchers](https://minecraft.wiki/w/Minecraft_Wiki:Projects/wiki.vg_merge/Microsoft_Authentication_Scheme),
[Nucleus releases](https://github.com/SplitScreen-Me/splitscreenme-nucleus/releases),
[the Yuzu settlement](https://www.engadget.com/makers-of-switch-emulator-yuzu-quickly-settle-with-nintendo-for-24-million-203204698.html),
[notices against Switch emulators in 2026](https://www.dsogaming.com/news/nintendo-is-trying-to-shut-down-almost-all-switch-emulators-including-eden-citron-kenji-nx-and-melonx/).
