# RX360

A Rust launcher in the style of the Xbox 360 Metro dashboard. Layout, timings and focus rules follow
[DashX360](https://github.com/ZivvoZ/dashx360) by zivvoz. The code, icons and sounds are new, and no
Xbox or game artwork is included.

## Download

[Download rx360.exe](https://github.com/Sunaez/RX360/raw/main/download/rx360.exe) (version 0.4.1, 64-bit Windows 10 or 11) and run it. There is nothing to install.

The file is not signed, so Windows may warn about it the first time: choose More info, then Run anyway.
It has been tested under Wine and on Linux, but not yet on a real Windows PC.

## Controls

| | Controller | Keyboard | Mouse |
|---|---|---|---|
| Move | D-pad, left stick | arrows, WASD | point |
| Select | A | Enter, Space | click |
| Back | B | Esc, Backspace, B | right click |
| Previous / next tab | LB / RB | Q, PgUp / E, PgDn, Tab | click a tab |
| First / last tab | LT / RT | | |
| Change tab | right stick | | |
| My Games; in it, sort A to Z or by recent | X | X | |
| Search; in My Games, choose artwork | Y | Y, F | |
| Settings | Start | | |
| Guide | Guide button, or Back + Start | Home, Ctrl+Alt+G | |
| Frame rate display | | F3 | |

In My Games, LB, RB and the right stick jump five games, and LT and RT jump to the previous or next letter.

Pressing A on the search box opens a keyboard on screen: X deletes, Y is space, the left stick click is
capitals, LT or RT is symbols, and Start searches.

Up to four Xbox 360 or other XInput controllers work at once, plugged in at any time. PlayStation and
Switch controllers are also read. The Guide shows the battery of a wireless Xbox controller.

## Guide

The Guide opens over the dashboard, or over a game while one is running. Left and right change page.
Closing it over a game gives control back to the game.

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

- This sends Steam the app numbers of your Steam games, and the titles in `games.json` that lack artwork.
  Turn it off with Guide > Settings > Download Artwork.
- **SteamGridDB** covers games Steam does not sell. In My Games, press Y on a game to search it and pick a
  cover, or press X there to pick the wide picture for the dashboard tiles. A picture you pick always wins.
- SteamGridDB needs your own free key. The first time, press A to open its website, sign in, make a key,
  copy it, then press X in the launcher. From then on it also fills in whatever Steam lacks, by itself,
  when it is sure of the game. The key is kept as plain text in `settings.json`; leave that file out if you
  share your folder.
- A game from `games.json` gets Steam's artwork only if Steam sells one with the same title, give or take an
  ending such as "Remastered". For the rest, use SteamGridDB, or set `cover` and `wide` yourself.
- Games with nothing found are tried again after a week, or straight away with Settings > Rescan Games.

## Making it yours

Everything lives in `%APPDATA%\RX360` (Settings > Data Folder opens it).
Versions before 0.4.1 were called Metro360; their folder is moved here the first time RX360 starts.

- `games.json` adds games that are not on Steam:
  ```json
  [{ "title": "My Game", "target": "D:\\Games\\MyGame\\game.exe", "args": "", "cover": "D:\\Art\\mygame.png", "wide": "D:\\Art\\mygame-wide.png" }]
  ```
- `tiles\<tile id>.png` puts a picture on a tile, for example `tiles\home.steam.png`. Use `.png` or `.jpg`.
- `background.png` replaces the background.
- `layout.json` replaces the tabs and tiles. Copy `layout.example.json`, which Data Folder writes, and edit it.
- `settings.json` holds the settings, including `gamertag`.

Use Settings > Rescan Games after changing games or pictures. Restart after changing the other files.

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
| `guide.rs` | the Guide's pages, rows and actions |
| `scene.rs` | state and time to quads and text |
| `render.rs`, `shader.wgsl` | draws them with wgpu |
| `images.rs` | decodes artwork on worker threads |
| `library.rs`, `art.rs` | Steam and `games.json`; artwork downloads |
| `pad.rs`, `input.rs` | what controller buttons mean; reading controllers |
| `osk.rs` | the on-screen keyboard |
| `picker.rs` | choosing artwork from SteamGridDB |
| `pace.rs` | frame timing |
| `audio.rs`, `platform.rs`, `main.rs` | sounds, Windows calls, window |
