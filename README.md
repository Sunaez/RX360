# RX360

A Rust launcher in the style of the Xbox 360 Metro dashboard. Layout, timings and focus rules follow
[DashX360](https://github.com/ZivvoZ/dashx360) by zivvoz. The code and sounds are new, and no Xbox or
game artwork is included. YouTube runs in [VacuumTube](https://github.com/shy1132/VacuumTube) by shy1132.
See [Credits](#credits).

## Download

[Download rx360.exe](https://github.com/Sunaez/RX360/raw/main/download/rx360.exe) (version 0.6.2, 64-bit Windows 10 or 11) and run it. There is nothing to install.

It has been tested under Wine and on Linux, but not yet on a real Windows PC.

### Is it safe?

The file is not signed, because that needs a paid certificate, so Windows does not know who made it and may
warn about it. Version 0.6.1 was stopped by Microsoft Defender as `Behavior:Win32/Execution.A!ml`, which is a
guess by a computer model from what a program does. Version 0.6.2 no longer does the things most like it:

- It **never downloads or runs an installer**, and never starts hidden commands.
- It **never changes what starts with Windows** unless you say so, and then only through the ordinary list
  of startup apps in Task Manager.
- It does not read Windows' record of the programs you open, and does not make up key presses.
- It does not ask for administrator rights, and takes the controller and DirectX 12 libraries only from the
  Windows folder.

What it does do: read which games and apps are installed and which windows are open, listen for the controller
and Ctrl+Alt+G, start what you choose, and fetch pictures and names from Steam, SteamGridDB, Microsoft and
GitHub over a secure connection.

Please leave your antivirus on. If it stops RX360, leave the file blocked and
[open an issue](https://github.com/Sunaez/RX360/issues) with the name it gives. You can check that a download
is the file published here by comparing the output of `certutil -hashfile rx360.exe SHA256` with
[rx360.exe.sha256](download/rx360.exe.sha256), ask
[Microsoft to look at it](https://www.microsoft.com/en-us/wdsi/filesubmission), or build it yourself.

Keep `rx360.exe` in a folder of its own, not in Downloads, where other files could get next to it.

## Controls

| | Controller | Keyboard | Mouse |
|---|---|---|---|
| Move | D-pad, left stick | arrows, WASD | point |
| Select | A | Enter, Space | click |
| Back | B | Esc, Backspace, B | right click |
| Details of a game or app | X | X | |
| My Games; inside a list, choose artwork | Y | Y, F | |
| Row of tabs | press the left stick, or Up from the top tiles | Up | click a tab |
| Previous / next tab | LB / RB, right stick | Q, PgUp / E, PgDn, Tab | click a tab |
| First / last tab | LT / RT | | |
| Settings | Start | | |
| Guide | Guide button, or Back + Start | Home, Ctrl+Alt+G | |
| Frame rate display | | F3 | |

On the row of tabs, hold the stick left or right to run along it, and press A or Down to go in. Going
right past the last tile enters the next tab at its left edge, and going left does the opposite.

In a list, LB, RB and the right stick jump a few along, and LT and RT jump to the previous or next letter.

On the on-screen keyboard X deletes, Y is space, pressing the left stick is capitals, LT or RT is
symbols, and Start is done.

Up to four Xbox 360 or other XInput controllers work at once, plugged in at any time. PlayStation and
Switch controllers are also read. The Guide shows the battery of a wireless Xbox controller.

## Games, apps and pins

- **Home** shows what you opened last, games and apps together. Only what you open from RX360 counts for apps.
- **My Games**, **My Apps** and **My Pins** have three menus under the heading: Sort by; Show me, which
  filters by genre or by where the game comes from; and View, which is one row of large covers or a grid.
  Each of the three remembers its own. Genres come from Steam.
- **X shows details**: where it comes from, what it is, and Play Now or Open, Pin, Change Artwork, Hide, and
  for Steam games the store page, achievements, properties and folder.
- **Add a game** or **Add an app**, next to the menus, takes any installed app or any program you browse for.
- My Apps lists what the Start menu lists, with the apps' own icons.
- **Use another app**: on a music, video or app tile press X, then Use Another App Here, and pick any
  installed app. The same screen can put the original back.
- If you have the app of a service such as Spotify or Discord installed, its tile opens the app and not
  the website.

## YouTube

The YouTube tile opens [VacuumTube](https://github.com/shy1132/VacuumTube), which shows YouTube's
television layout and works with a controller. It is a separate program by shy1132 under the MIT licence.
RX360 does not contain it and does not install it. If you do not have it, pressing the tile asks whether to
open its download page on GitHub in your browser, or YouTube's website. Once you have installed it, press the
tile again.

If you have it, RX360 looks for a newer version each time it starts. If there is one, pressing the tile offers
its download page. You can also keep the one you have, or skip that version.

## Profile

Your name and picture are those of the Steam account that is signed in on this PC. They are read from
Steam's own files, and from your public Steam profile if they are not there. Without Steam, it is your name
in Windows.

**Settings > Profile** changes both. **Gamer picture** opens folders of pictures:

- **Xbox 360**, the ones that came with the console, and **Xbox One** and **Xbox Series X|S**
- a folder for each game that had its own on the Xbox 360 or later, such as Halo 3 or Gears of War 2
- the profile pictures Steam has for the games you have installed
- a folder for each folder you make in `%APPDATA%\RX360\gamerpics`, with the pictures in it
- **Custom image**, always the last one, for any picture on this PC

RX360 contains none of these pictures. It knows their addresses, and your PC fetches them from Microsoft's
and Steam's own servers when you look at a folder. They belong to Microsoft and the makers of the games, and
they will be gone if those servers ever stop. The one you choose is kept on your PC.

Steam is asked with your Steam number and the app numbers of your games. Microsoft
only sees which pictures are fetched.

## Friends

The Social tab and the Guide show which of your Steam friends are online and what they are playing. Steam
only tells this to programs with a key, so you need your own, which is free: open Friends, press A to open
Steam's key page, register one, copy it, then press X. Your friends list must be visible to you on Steam,
and Steam must have been signed in on this PC. The key is kept as plain text in `settings.json` and is sent
only to Steam.

## Starting with Windows

Both are in Settings > Start-Up, and off at first.

- **Start with Windows** waits in the background, so that the Guide button opens the Guide over whatever
  you are doing. Closing the dashboard's window leaves this running; Settings > Exit ends it.
- **Open the dashboard at start-up** opens the dashboard after you sign in. Windows starts such programs a few
  seconds after the desktop. You may have to bring it forward yourself if something else opens over it.

Both use the ordinary list of startup apps, where Task Manager can also turn them off. If you move `rx360.exe`
or use a new copy, it asks before anything changes. Versions before 0.6.2 used a scheduled task, which is
removed when you answer yes or no.

## Guide

The Guide opens over the dashboard, or over a game or any other program. Its five sections, Games & Apps,
Profile, Home, Music and Settings, are always all in view. Left and right change section.

- **Return to Game** goes back to the game you were in last, even if you have opened other programs since or
  minimised it. Its name is on the row.
- **Music** shows what is playing with its cover, how far along it is, previous, play and next, and the
  volume. It works with players that tell Windows what they play, such as Spotify and most browsers.
- Over a game, use Ctrl+Alt+G, or the Guide button or Back + Start on an Xbox controller. Other
  controllers can open it only while the launcher is in front.
- It cannot appear over games in exclusive full screen. Use borderless or windowed mode for those.
- Windows Game Bar and Steam also react to the Guide button. Turn that off in their settings, or use
  Back + Start.
- A game may still see button presses while the Guide is open, so pause first.

## Frame rate

V-sync is always on, and the launcher draws one frame per screen refresh at whatever rate Windows has
set for the screen, moving with the window between screens. Set the rate in Windows under Display >
Advanced display. When nothing moves it draws nothing. Press F3 to see the rate it reaches; while that
is showing it draws all the time.

## Artwork

Covers come from Steam's own files on this PC first. Anything missing is downloaded from Steam's public
store and kept in `%APPDATA%\RX360\art`. No account or key is needed.

- This sends Steam the app numbers of your Steam games, and the titles of games you added that lack artwork.
  Turn it off with Settings > Games & Apps > Download artwork.
- **SteamGridDB** covers games and apps Steam does not sell. Press Y on one in a list, or choose Change
  Artwork in its details, to search and pick a cover. X there changes to the wide picture for the dashboard
  tiles, then the background. A picture you pick always wins.
- SteamGridDB needs your own free key. The first time, press A to open its website, sign in, make a key,
  copy it, then press X in the launcher. From then on it also fills in whatever Steam lacks, by itself,
  when it is sure of the game. The key is kept as plain text in `settings.json`; leave that file out if you
  share your folder.
- A game you added gets Steam's artwork only if Steam sells one with the same title, give or take an
  ending such as "Remastered". For the rest, use SteamGridDB, or set `cover` and `wide` in `games.json`.
- Games with nothing found are tried again after a week, or straight away with Settings >
  Games & Apps > Look for games and apps again.

## Settings

| Menu | What is in it |
|---|---|
| Personalise | background (eight colours, your own picture, or the last game you played), tile colour, tile style |
| Profile | gamer picture, name, Steam friends |
| Sounds | style, volume, on or off, your own sounds |
| Display | full screen, clock, frame rate, whether it hides when a game starts |
| Games & Apps | artwork, SteamGridDB key, adding games and apps, hidden ones, looking again |
| Start-Up | starting with Windows |
| System | data folder, version, exit |

**Glass**, one of the three tile styles, bends and blurs what is behind the tiles, like a thick piece of
glass with light on its edges.

**Sounds** come in seven styles: RX360, Xbox 360, Wii, PlayStation, Switch, GameCube and 8-bit. The ones
named after a console are new sounds in its style. They are not recordings, because those belong to the
makers of the consoles. To use sounds of your own, choose Add my own sounds: it opens a folder with a note
that says what to call them. WAV, MP3 and OGG files work.

## Files

Everything lives in `%APPDATA%\RX360` (Settings > System > Open the data folder).
Versions before 0.4.1 were called Metro360; their folder is moved here the first time RX360 starts.

- `games.json` and `apps.json` hold what you added. They can also be edited by hand:
  ```json
  [{ "title": "My Game", "target": "D:\\Games\\MyGame\\game.exe", "args": "", "cover": "D:\\Art\\mygame.png", "wide": "D:\\Art\\mygame-wide.png" }]
  ```
- `tiles\<tile id>.png` puts a picture on a tile, for example `tiles\home.steam.png`. Use `.png` or `.jpg`.
- `library.json` holds your pins, hidden items and changed tiles.
- `layout.json` replaces the tabs and tiles. Copy `layout.example.json`, which appears when you
  open the data folder from Settings, and edit it.
- `settings.json` holds the settings.

Use Settings > Games & Apps > Look for games and apps again after changing games or pictures. Restart after changing the other files.

## Building

On Windows, with Rust installed: `cargo build --release`.

From Linux: `rustup target add x86_64-pc-windows-gnu`, install mingw-w64, then
`cargo build --release --target x86_64-pc-windows-gnu`.

`cargo test` runs the tests. `rx360 --shot out.png "rb rb"` draws a scene to a file without a window,
and `rx360 --bench 540` times frames against a 540 Hz screen.

## Code

| File | Does |
|---|---|
| `state.rs` | tabs, focus, settings; input in, effects out |
| `shelf.rs`, `lists.rs` | My Games, My Apps, My Pins and details; choosing an app, questions |
| `settings.rs`, `gamer.rs` | the settings menus; choosing a gamer picture |
| `guide.rs`, `recall.rs` | the Guide's sections, rows and player; which game was in front last |
| `friends.rs`, `tube.rs` | Steam friends; finding VacuumTube |
| `scene.rs`, `screens.rs` | state and time to quads and text |
| `render.rs`, `shader.wgsl` | draws them with wgpu |
| `images.rs`, `brands.rs` | decodes pictures on worker threads; service logos |
| `library.rs`, `apps.rs`, `art.rs` | games; installed apps and their icons; artwork and Steam's answers |
| `media.rs` | what is playing, and the volume |
| `pad.rs`, `input.rs` | what controller buttons mean; reading controllers |
| `osk.rs`, `picker.rs` | the on-screen keyboard; choosing artwork from SteamGridDB |
| `pace.rs` | frame timing |
| `audio.rs`, `platform.rs`, `main.rs` | sounds, Windows calls, window |

## Credits

- [DashX360](https://github.com/ZivvoZ/dashx360) by zivvoz: the layout, timings and focus rules followed here.
- [VacuumTube](https://github.com/shy1132/VacuumTube) by shy1132, MIT licence: YouTube.
- [Simple Icons](https://simpleicons.org), CC0: the logos of services.
- [Tabler Icons](https://tabler.io/icons), MIT licence, copyright (c) 2020-2026 Paweł Kuna: the Disney+ logo.
- Artwork from Steam and [SteamGridDB](https://www.steamgriddb.com), and gamer pictures from Xbox and Steam, downloaded on your PC.
- [x360db](https://github.com/xenia-manager/x360db): the numbers of Xbox 360 games, used to find their gamer pictures.

The full notices are in [THIRD-PARTY.md](THIRD-PARTY.md). Names and logos belong to their owners. RX360 is
not connected with Microsoft, Xbox, Valve, Google or any of the services on its tiles.
