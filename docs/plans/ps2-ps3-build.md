# How it is built: PS2 and PS3

What the user sees is in [ps2-ps3.md](ps2-ps3.md), and that file decides. This one is about the code. Facts about other
projects were read from their source code and live services on 31 December 2026 and 1 January 2027. What could not be checked is marked **To
test**.

PS2 is built, in `src/ps2` and `src/emu`, and runs with PCSX2 2.6.3 under Wine with a made-up BIOS and disc. A real game on
Windows is still to be tried. PS3 is built, in `src/ps3`. What was tried
of it, and what was not, is under *PS3, with RPCS3*.

| | Difficulty | What decides it |
|---|---|---|
| Shared groundwork | Medium | Must not change how Xbox 360 games work |
| PS2 (PCSX2) | Medium | Good command line, names for 12,645 discs included |
| PS3 (RPCS3) | Medium to hard | Firmware, several ways games are stored, long first starts |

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
| `title.rs`: `scan`, and `library.rs`: `look`, `before` | `emu/scan.rs`, given a reader for one file | PS2, PS3 |
| `menu.rs`: `Stage`, asking for the emulator, the waiting game (`next`) | `emu/menu.rs` | all |

**Then make the places that name the Xbox general:**

- `Source::Xbox` gets siblings `Ps2` and `Ps3` in `library.rs`, with a label and a filter each in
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
**Tried:** `sevenz-rust2`, as RX360 has it now, unpacks both, PCSX2
2.6.3 (27 MB, 126 MB unpacked) and RPCS3 0.0.44 (37 MB, 144 MB), in 2 to 3 seconds. The SHA-256 from `update.rpcs3.net` fits the file.

## Proof, before anything else

What decides whether it is seamless can only be seen on Windows. A small script starts each emulator with a folder of its own, the
settings below and one game. To look at:

| | PCSX2 | RPCS3 |
|---|---|---|
| No wizard, no welcome | `UI/SetupWizardIncomplete = false` | `--no-gui`; if it still shows, `infoBoxEnabledWelcome = false` |
| Closes without asking | `UI/ConfirmShutdown = false`. **It is on by default** | `confirmationBoxExitGame = false`, the same |
| Waits while the Guide is open | `UI/PauseOnFocusLoss = true` | `Pause emulation on RPCS3 focus loss: true` |
| Ends with the game | `-batch` | `Exit RPCS3 when process finishes: true` |
| Controllers | `XInput-0/A` and so on | Handler `XInput`, device `XInput Pad #1` |
| Nothing flashes up between | Look | Look |

**Started with [tools/ps2-test](../../tools/ps2-test)**, which is that script for PCSX2. Run under Wine with the real PCSX2 2.6.3, a made-up BIOS and a made-up
disc, as real ones are not ours to use here:

- No wizard and no main window. The game's window is full screen after 1.2 s.
- With another window in front it pauses, and goes on afterwards.
- It closes without a question, in 4 to 5 s. **Its main window flashes up for a moment while it does.** RX360 has to be in front before it asks to close.
- Without a sound card it shows a message of its own. Look for one first, and write `SPU2/Output/Backend = Null` if there is none. To test.
- It warns on the screen about a changed speed. `EmuCore/WarnAboutUnsafeSettings = false` stops that.

Only real games on a real PC can show whether codes load, how fast it is, and whether controllers work.

Both count controllers by XInput's numbers, which are the ones RX360 keeps.

## 1. PS2, with PCSX2

The best fit after Xenia. Read in the source of the release, v2.6.3, and looked for in its program: `-batch`, `-nogui`, `-fullscreen`, `-fastboot`,
`-portable`, `-logfile`, `--` and the file. **`-datapath` and `-gamecfg` are only in newer code, not in 2.6.3.** They are not needed, see 3.

1. **Get it** from the releases of `PCSX2/pcsx2` on GitHub, by the same path as Xenia. Pick stable releases only.
2. **BIOS.** PCSX2 needs one from the user's own console, and RX360 must not offer or link to any. Look for one
   first, then ask once, check its size and contents, and copy it to `pcsx2\bios`. PCSX2's guide to reading it from a console is
   `docs/setup/bios` on its site; that is the only link.
3. **One settings file, written before each start.** `-portable` keeps all data beside the program. RX360 writes `inis\PCSX2.ini` anew
   every time, from what is chosen for all games, for this game and by this person. So nothing of the last game is left in it, and there is no need for a
   file for each game. Needed: `UI/SettingsVersion = 1`, or PCSX2 throws the file away, and the lines under *Proof*. What is missing in
   it has PCSX2's own value. A newer PCSX2 may want another number: read it from a file that it made itself.
4. **Read the games.** ISO: `SYSTEM.CNF` on the disc names the serial, such as `SLUS-20062`. PCSX2 comes with
   `GameIndex.yaml`, with names for 12,645 serials; use `name-en` where there is one. CHD, CSO and others: go by the
   file name at first, and take the serial from the log after the first start. `on_disc` in `title.rs` shows how to read a disc, but the Xbox's format is another one.
5. **Covers.** `raw.githubusercontent.com/xlenore/ps2-covers/main/covers/default/<serial>.jpg`, the list PCSX2 users take: 10,215 of 12,838,
   by its own count. No key. Then SteamGridDB by title, with the user's key. Ask its keeper before RX360 uses it for everybody.
6. **One person, one set of saves.** `Folders/MemoryCards` and `Folders/Savestates` name that person's folder. The BIOS folder is the same for all.
   No profile has to be made.
7. **Controllers.** Write up to four into the settings (`[Pad1]` and on), in the order of the Guide's controller numbers. More than two
   need `MultitapPort1`. Then the
   players are `Pad1`, `Pad3`, `Pad4` and `Pad5`, as `Pad2` is the second place of the console. Set it only if three or more are on when the game starts. **To test:** that games for two do not mind.
8. **Settings.** All in `EmuCore` and `EmuCore/GS`:

   | Row | Written |
   |---|---|
   | Optimised settings | `EnableGameFixes`, `EnablePatches`. PCSX2 has them on. They come from its `GameIndex.yaml` |
   | Frame rate | The name of the code under `[Patches]`, `Enable = 60 FPS`, and `EmuCore/Speedhacks/EECycleRate` |
   | Widescreen | `EnableWideScreenPatches`, `AspectRatio = 16:9` |
   | Quality | `upscale_multiplier`: 1, 2, 3, 4. To be settled by trying |
   | Sharpening | `CASMode`: 0, 1, 2 |
   | V-Sync | `VsyncEnable` |
   | Graphics | `Renderer`: -1 automatic, 3 DirectX 11, 15 DirectX 12, 14 Vulkan, 13 the software one for *Safer* |

   **Codes.** `resources\patches.zip` in PCSX2 has 4,471 files for 4,257 discs, named `<serial>_<CRC>.pnach`, with a heading for each code. 808 files have
   one for the frame rate, mostly `60 FPS`, `50 FPS` or `50/60 FPS`; take every heading with "fps" but menus, crashes, cutscenes, split screen, 30 FPS and the one
   that only shows the number. The CRC is that of the program on the disc: all its 32-bit words put together with XOR. 38 discs with such a code have more
   than one file, so the serial alone is not enough. PCSX2 uses a code if its heading is in the list `Patches/Enable`.

   **The speed.** The description of a code names it: 130 % in 367 of them, 180 % in 152, 300 % in 10. These are 1, 2 and 3 for `EECycleRate`. 221 say
   that more speed is needed but no number; begin with 1. 66 say nothing; leave it at 0.

   **A file of the user's own** goes to `patches\<serial>_<CRC>.pnach`. PCSX2 then takes that file *instead of* its own, so write both into it.
9. **Notes:** `compat` in `GameIndex.yaml` is there for 2,971 of its 12,919 entries, nearly all of them good. Ask first only for 1 and 2.
10. **When it fails:** read the log given with `-logfile`. "Safer" means the software renderer.

Later: achievements from RetroAchievements, which PCSX2 supports and which need an account there.

**Done when:** all nine points of the bar hold for an ISO, with nothing asked but the emulator and the BIOS.

## 2. PS3, with RPCS3

More work than the PS2, mostly because of firmware, the ways games are stored, and long first starts.

1. **Get it** from `update.rpcs3.net`, which answers with address, size and SHA-256. Only accept addresses under
   `github.com/RPCS3/`, as RPCS3 does itself. There are builds almost daily: look weekly, not daily, or the version to go
   back to is always yesterday's.
2. **Its own folder.** The environment variable `RPCS3_CONFIG_DIR` puts everything in `rpcs3\data`. `platform::run` has to
   learn to pass variables.
3. **Firmware.** The user downloads `PS3UPDAT.PUP` from Sony's site; RX360 opens that page and watches Downloads.
   Install it with `--headless --installfw <file>`. It must be headless: otherwise RPCS3 asks with a window of its own, and
   `--no-gui` refuses to install at all. Its code says that it
   installs and ends with `--headless`.
4. **Read the games.** Folders with `PS3_GAME\PARAM.SFO`, a simple format, give title, ID and kind. `ICON0.PNG` and
   `PIC1.PNG` beside it need no download, but lie flat. Upright covers: `art.gametdb.com/ps3/cover/<US, EN, JA>/<ID>.jpg`, small, and
   `coverHQ` for a large one. 20 of 24 discs picked at random had one. No key. Ask GameTDB first. Games installed from packages are in `dev_hdd0\game`.
   ISO files: RPCS3 opens them, and CHD as well, and wants a key for
   those that are locked. RX360 has to see that before the start; **to test** how. Installing packages (`--installpkg`) comes later, as they also need licence files.
5. **Start** with `--no-gui --fullscreen --user-id <id>` and the path.
6. **Profiles.** A person is an eight-digit number and a folder under `dev_hdd0\home`, with the name in `localusername`.
   That is far simpler than the Xbox's file.
7. **Controllers.** Write the input file for XInput. Leave the PS button free, so that it does not fight RX360's Guide.
8. **Settings.** RPCS3 has what A1eNaz's list is for Xenia: a database with a configuration for single games, at
   `api.rpcs3.net/config/?api=v1`. Fetch and keep it like the wiki pages, lay the user's choices over it, and pass the result
   with `--config`. Asked live: 2,302 games, 1,136 of them discs, none with more than 328 characters.

   **Codes.** `rpcs3.net/compatibility?patch&api=v1&v=1.2` answers with one YAML text of 3.5 MB and its SHA-256: 2,792 codes, 1,122 serials, 476
   titles. 633 are for the frame rate, mostly `Unlock FPS` and `60 FPS`. Put it in `patches\patch.yml`, and what is on into
   `config\patch_config.yml`: hash, name, title, serial, version, `Enabled: true`. It repeats the names of anchors, which some YAML readers refuse; the
   one RX360 takes has to allow that. Each code is for one version of a game, `01.00` being the disc: only 96 of 702 serials have one for that or for all
   versions. 246 of the notes also name `Vblank Rate`, and 71 the frame limit. Those have to be set with it, so show only codes whose notes were understood.

   **To find out:** whether the update of a game can be had from Sony's own server, and may be. It is a package like those from the Store.
9. **Say what to expect.** RPCS3's list has 6,811 entries, of which 5,165 are Playable and 1,421 Ingame. Show this under X,
   and ask before starting one that is known not to work.
10. **Slow first start.** RPCS3 compiles a game the first time, which can take many minutes. The launch screen gives up after
    150 seconds (`PATIENCE` in `play.rs`). For the PS3 it must stay as long as the program runs, and say that the first time
    takes long.

11. **Getting games ready.** Start one, wait until its window shows a picture and its log says that compiling has ended, close it, take the
   next. Keep for each game and version of RPCS3 that it was done, as a new RPCS3 may have to do it again. **To test:** how often that
   happens. If with every version, look for new ones monthly.

**Trophies** are in `src/ps3/trophies.rs`. A game has a set of them in `PS3_GAME\TROPDIR\<set>\TROPHY.TRP`, which RPCS3
unpacks to `dev_hdd0\home\<person>\trophy\<set>`: `TROPCONF.SFM` is the list as XML, `TROPUSR.DAT` says which are unlocked
and when, and `TROP000.PNG` and so on are the pictures. RPCS3 writes the second one at the moment something is unlocked, so
RX360 looks at it every three seconds while a game runs. RPCS3's own message is turned off. The names of the sets are kept
with what was found in the folders, as they can be read from a locked ISO too.

**Done when:** all nine points hold for a game in a folder, with nothing asked but the emulator and the firmware.

**Tried**, with the Windows program and RPCS3 0.0.44-20816 under Wine, on RPCS3's own small test programs laid out as
discs: finding them, starting one from its tile, full screen at about 60 frames a second, pausing when it is not in front,
closing it and coming back to its tile, and RPCS3's error windows told in RX360's words. RPCS3, its lists and covers were
fetched from the live services, and the code list was read as RPCS3 reads it for all 1,122 games. A made-up `PS3UPDAT.PUP`
was found in Downloads, refused by RPCS3, and the user told so.
A made-up set of four trophies was listed before the first start and after it, and each was noticed within seconds while the
game ran.

**To test**, on a real PC: Sony's real file going in, any real game, updates from `.pkg` files, codes at work in a game,
trophies of a real game, the message about one over a game (Wine has no see-through windows),
the count of parts during a long first start, controllers, sound, the Guide over a PS3 game, and whether RPCS3's own
loading page stays out of sight. Wine gave the right order of windows, but its screen does not follow that order.

**Left for later:** getting all games ready in advance, games from the PlayStation Store, and fetching game
updates from Sony.

## What each step also needs

- **Words** for all new menus in `assets/languages.tsv`.
- **README**: what is downloaded, from whom, and that RX360 has no games, BIOS, firmware or keys. "Is it safe?" names Xenia as
  the only program it gets.
- **THIRD-PARTY.md**: PCSX2 and RPCS3 (GPL).
- **Tests** like Xenia's: a pretend server, small made-up files for each format, damaged ones too, and one ignored test that
  gets the real thing.
- **The corner of a cover:** *Running* is at the bottom left and the pin at the top right, so the console fits at the bottom right. `cover()` in
  `screens.rs`. Text in a dark pill, as the signs of consoles belong to their makers.
- **Trying it on a real Windows PC** with games, a graphics card and several controllers. Automatic tests cannot show that a
  game runs. This is the part only a person can do.

Each part should be a pull request of its own, as every push to `main` becomes a release. Groundwork goes first and alone.

## Sources

Read as source code: [PCSX2](https://github.com/PCSX2/pcsx2/blob/master/pcsx2-qt/QtHost.cpp) and
[RPCS3](https://github.com/RPCS3/rpcs3/blob/master/rpcs3/rpcs3.cpp). Asked live: RPCS3's update,
compatibility and settings lists, [ps2-covers](https://github.com/xlenore/ps2-covers) and GameTDB's covers.
