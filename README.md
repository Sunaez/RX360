# RX360

A fast launcher for your PC games and apps in the style of the Xbox 360 Metro dashboard, written in Rust. It works
with a controller, has a Guide that opens over games, and runs at the full refresh rate of your screen.

| | |
|---|---|
| ![The dashboard, with a game that is running](docs/dashboard.png) | ![The Guide with the music player](docs/guide.png) |
| ![My Games](docs/games.png) | ![Personalise, with glass tiles](docs/personalise.png) |

Layout, timings and focus rules follow [DashX360](https://github.com/ZivvoZ/dashx360) by zivvoz. The code is new,
and no Xbox or game artwork is included. YouTube runs in [VacuumTube](https://github.com/shy1132/VacuumTube) by
shy1132. See [Credits](#credits).

## Install

For 64-bit Windows 10 or 11, the newest version:

- **[RX360.msi](https://github.com/Sunaez/RX360/releases/latest/download/RX360.msi)**, the installer. It puts RX360 in the
  Start menu, and on the desktop if you like. It is for your user only and asks for no administrator rights.
- [rx360.exe](https://github.com/Sunaez/RX360/releases/latest/download/rx360.exe), only the program, if you would rather
  not install anything. Keep it in a folder of its own, not in Downloads, where other files could get next to it.

Every version, with its notes, is on the [Releases](https://github.com/Sunaez/RX360/releases) page. What is new is in
[CHANGELOG.md](CHANGELOG.md).

| To | Do this |
|---|---|
| Change the shortcuts, or repair it | Windows Settings > Apps > Installed apps > RX360 > Modify |
| Update it | choose Update now when RX360 offers it, or go to Settings > System > Check for updates |
| Uninstall it | Settings > System > Uninstall RX360, or Windows Settings > Apps > Installed apps |

RX360 looks for a newer version on GitHub each time it is started, and when the dashboard is opened again an hour
or more after the last look. It asks before it installs anything. You can turn this off under Settings > System > Check automatically. You can also update by
running the installer of a newer version. Your shortcuts and settings stay. To go back to an older version,
uninstall first, because the installer refuses to replace a newer one.

Uninstalling keeps your settings, pins and pictures. To remove them too, delete the folder `%APPDATA%\RX360`.

If you used `rx360.exe` on its own before, your settings are found by the installed one. Delete the old file, and if
RX360 started with Windows, open the installed one and answer its question about that.

### Is it safe?

The files are not signed, because that needs a paid certificate, so Windows does not know who made them and may
warn about them. Version 0.6.1 was stopped by Microsoft Defender as `Behavior:Win32/Execution.A!ml`, which is a
guess by a computer model from what a program does. Versions from 0.6.2 on do not do the things most like it:

- It runs an installer only to **update itself, after you choose Update now**: `RX360.msi` from this project's
  releases, checked against the release's `SHA256SUMS.txt`, with Windows' own progress window. It never
  starts hidden commands.
- It **never changes what starts with Windows** unless you say so, and then only through the ordinary list
  of startup apps in Task Manager.
- It does not read Windows' record of the programs you open, and does not make up key presses.
- The installer only copies the program and makes the shortcuts. After an update from inside RX360 it opens
  RX360 again.
- It ends another program only if you choose "End it now", after that program did not close when asked.
- It turns off or restarts the PC only if you choose that in the power menu and confirm it.
- It does not ask for administrator rights, and takes the controller and DirectX 12 libraries only from the
  Windows folder.

What it does do: read which games and apps are installed and which windows are open, listen for the controller
and Ctrl+Alt+G, start what you choose, and fetch pictures and names from Steam, SteamGridDB, Microsoft and
GitHub over a secure connection.

Each version is installed, started, updated and uninstalled on a Windows machine at GitHub, where Microsoft Defender
also scans the files ([see the results](https://github.com/Sunaez/RX360/actions)). That scan looks at the files only. What
stopped 0.6.1 was how it behaved while running, which such a scan does not show.

Please leave your antivirus on. If it stops RX360, leave the file blocked and
[open an issue](https://github.com/Sunaez/RX360/issues) with the name it gives. You can check that a download
is the file published here by comparing the output of `certutil -hashfile RX360.msi SHA256` with
[SHA256SUMS.txt](https://github.com/Sunaez/RX360/releases/latest/download/SHA256SUMS.txt), ask
[Microsoft to look at it](https://www.microsoft.com/en-us/wdsi/filesubmission), or build it yourself.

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
| Power options | hold the Guide button, or Back + Start | Guide > Settings > Power | Guide > Settings > Power |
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
- **X shows details**: where it comes from, what it is, and Play Now or Open, Pin, Change Artwork, Remove from
  Recent, Hide, and for Steam games the store page, achievements, properties and folder.
- **Add a game** or **Add an app**, next to the menus, takes any installed app or any program you browse for.
- My Apps lists what the Start menu lists, with the apps' own icons.
- **Use another app**: on a music, video or app tile press X, then Use Another App Here, and pick any
  installed app. The same screen can put the original back.
- If you have the app of a service such as Spotify or Discord installed, its tile opens the app and not
  the website.

## Playing

- A **launch screen** shows the game while it loads. B goes back to the dashboard, and the game still opens.
- What is open is marked **Running**. Choosing it again goes back to it.
- **Close** a game, app or website from the Guide, or from its details. RX360 asks it to close, as its own close
  button would. If it is still open after a few seconds, you can go to it, leave it, or end it.
- A website opens in a new window of your own browser, so that closing it leaves your other tabs alone.
- The dashboard **comes back** when a game closes. That takes a second or two, and up to five if the game was open
  only briefly, because some games close their first window and open another.

All of this can be changed under Settings > Launching.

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

**Several people** can each have a profile, with pins, a history, a theme, a name and a picture of their own: Settings
> Profile > Switch profile. The first time RX360 starts, it asks who is
signing in: your Steam profile, a default one with your Windows name, or a new one. When there is more than one
profile, it asks who is playing each time it is started or opened again. **Auto Sign-In**, in the Guide under
Settings > Profile, signs one profile in without asking. Profiles have no passwords. Removing one moves
its files to `%APPDATA%\RX360\profiles\removed`.

RX360 has short animations of its own when it starts, when someone signs in and when it closes. **A** or **B**
skips the first two, and Settings > Accessibility > Animations makes them faster or turns them off.

In the Guide, **X** signs out, after asking. Signed out, the Guide offers to sign in or to make a new profile, and
**X** signs in. Games that are open stay open. **Y** goes to Home. At the top of the Guide is the number of the
controller you are using: Xbox controllers have the number Windows gives them, and others get the next free one,
up to 8.

Steam is asked with your Steam number and the app numbers of your games. Microsoft
only sees which pictures are fetched.

## Friends

The Social tab and the Guide show which of your Steam friends are online and what they are playing. Steam
only tells this to programs with a key, so you need your own, which is free: open Friends, press A to open
Steam's key page, register one, copy it, then press X. Your friends list must be visible to you on Steam,
and Steam must have been signed in on this PC. The key is kept as plain text in `settings.json` and is sent
only to Steam.

## Achievements

Open the Guide, go to Profile and choose Achievements. All your installed Steam games are there, the last played first,
with how many achievements you have in each. Choose a game to see them. You can also press X on a game and choose
Achievements. It uses the same Steam key as Friends.

A game's achievements are a grid of their pictures, with the words of the one you are on below: what it is for, how many
of all players have it, and when you unlocked it. X changes to a list and back. Yours come first, the newest at the top.
Then come the locked ones, in grey and with a lock, from what most players have to what fewest have. Rare means that
fewer than one player in ten has it. Secret achievements stay secret until you unlock them. Y opens Steam's own page.

To show this, Steam is sent your key, your Steam number and the app numbers of your games. How far along you are is
kept on your PC, so that it is there at once the next time.

## Starting with Windows

Both are in Settings > Start-Up, and off at first.

- **Start with Windows** waits in the background, so that the Guide button opens the Guide over whatever
  you are doing. Closing the dashboard's window leaves this running; Settings > Exit ends it.
- **Open the dashboard at start-up** opens the dashboard after you sign in. Windows starts such programs a few
  seconds after the desktop. You may have to bring it forward yourself if something else opens over it.

Both use the ordinary list of startup apps, where Task Manager can also turn them off. If you move `rx360.exe`
or use a new copy, it asks before anything changes. Versions before 0.6.2 used a scheduled task, which is
removed when you answer yes or no.

If the dashboard opens late, `start-up.txt` in the data folder tells why. It says how long Windows waited before it
started RX360, and how long RX360 then took. Windows [holds startup apps back](https://learn.microsoft.com/windows/win32/setupapi/run-and-runonce-registry-keys)
on purpose, and RX360 cannot change that. Having fewer of them on in Task Manager helps.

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

### Power options

A tap of the Guide button opens the Guide. Hold it, or Back + Start, for one second, and a power menu like the
Xbox 360's opens instead. This works over a game too, and when the dashboard is out of sight. The menu is also under Power in the
Guide's Settings.

- **Exit Dashboard** takes the dashboard off the screen and the taskbar. RX360 goes on in the background, so the
  Guide button still opens the Guide. Choose Home there, or start RX360 again, to have the dashboard back.
- **Turn Off Controller** turns off the wireless Xbox controller you used last. Windows has no official way to do
  this, so some controllers, mostly those on Bluetooth, stay on. The menu then says so.
- **Sleep**, **Restart**, **Shut Down** and **Sign Out** are for the PC. All but Sleep ask first. Programs with
  something unsaved can still hold it up, as they can from the Start menu.
- **Turn Off Launcher** ends RX360. The Guide button does nothing until you start it again.

Windows, its Game Bar and Steam may have something of their own for a held Guide button. Back + Start avoids that.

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
| Personalise | theme, background, pattern, colours, tile style, corners, gaps, what is selected, names, colours of the Guide |
| Profile | gamer picture, name, Steam friends, switching profile |
| Sounds | style, volume, on or off, your own sounds |
| Display | full screen, which screen, clock, date, button names, first tab, frame rate |
| Accessibility | language, text size, high contrast, animations |
| Games & Apps | artwork, SteamGridDB key, adding games and apps, hidden ones, history, looking again |
| Launching | launch screen, whether it hides and comes back, websites |
| Start-Up | starting with Windows |
| System | data folder, version, exit |

**Themes** set everything in Personalise at once. Save as my theme writes yours to `%APPDATA%\RX360\themes` as a
small file, and files from others work when you put them there.

**Languages** are English, Spanish, French, German, Italian and Brazilian Portuguese. The translations have not been
checked by native speakers yet, so corrections are welcome. Add a language opens a folder with a note on how to make
one, or how to change a text.

**Glass**, one of the three tile styles, bends and blurs what is behind the tiles, like a thick piece of
glass with light on its edges.

**Sounds** come in twelve styles:

- RX360, and new sounds in the style of the Xbox 360, Wii, PlayStation, Switch, GameCube and 8-bit games. These are
  not recordings, because those belong to the makers of the consoles.
- The real sounds of Android, Ubuntu and KDE, which are free to share.
- The real sounds of the Steam Deck and of Windows, played from the copies that Steam and Windows have on your PC.
  They are only offered if they are there.

To use sounds of your own, choose Add my own sounds: it opens a folder with a note that says what to call them.
WAV, MP3 and OGG files work. Each folder you make in there becomes a style with that folder's name.

## Files

Everything lives in `%APPDATA%\RX360` (Settings > System > Open the data folder).
Versions before 0.4.1 were called Metro360; their folder is moved here the first time RX360 starts.

- `games.json` and `apps.json` hold what you added. They can also be edited by hand:
  ```json
  [{ "title": "My Game", "target": "D:\\Games\\MyGame\\game.exe", "args": "", "cover": "D:\\Art\\mygame.png", "wide": "D:\\Art\\mygame-wide.png" }]
  ```
- `tiles\<tile id>.png` puts a picture on a tile, for example `tiles\home.steam.png`. Use `.png` or `.jpg`.
- `library.json` holds your pins, history, hidden items and changed tiles.
- `profiles.json` lists the profiles, and `profiles` has the settings and pins of every one but the first.
- `themes`, `languages`, `sounds` and `gamerpics` hold what you add.
- `layout.json` replaces the tabs and tiles. Copy `layout.example.json`, which appears when you
  open the data folder from Settings, and edit it.
- `settings.json` holds the settings.

If `games.json` or `apps.json` has a mistake in it, RX360 says which line and leaves the file as it is. A damaged
`settings.json`, `profiles.json` or `library.json` is renamed, for example to `settings-damaged.json`, so that it
is not written over.
- `start-up.txt` tells how long the last start took, step by step.

Use Settings > Games & Apps > Look for games and apps again after changing games or pictures. Restart after changing the other files.

## Building

On Windows, with Rust installed: `cargo build --release`.

From Linux: `rustup target add x86_64-pc-windows-gnu`, install mingw-w64, then
`cargo build --release --target x86_64-pc-windows-gnu`.

The installer is made on Linux, with `wixl` and `msitools`: `installer/build.sh rx360.exe RX360.msi`.

`cargo test` runs the tests. `rx360 --shot out.png "rb rb"` draws a scene to a file without a window,
and `rx360 --bench 540` times frames against a 540 Hz screen.

### Making a release

[The workflow](.github/workflows/build.yml) tests every change, and tries the installer on Windows. **Every push to
`main` that passes is released as a new version**, which installed copies then offer as an update. The number is the
next one after the newest release, such as 0.8.3 after 0.8.2. To skip ahead, say to 0.9.0, raise the version in
`Cargo.toml` and run `cargo build` so that `Cargo.lock` follows.

The release notes are the section of `CHANGELOG.md` with that number. Without one, they are the messages of the
commits since the last release. Put `[skip ci]` in the last commit message to push without releasing.

## Code

| File | Does |
|---|---|
| `state.rs` | tabs, focus, settings; input in, effects out |
| `shelf.rs`, `lists.rs` | My Games, My Apps, My Pins and details; choosing an app, questions |
| `settings.rs`, `gamer.rs` | the settings menus; choosing a gamer picture |
| `guide.rs`, `recall.rs` | the Guide's sections, rows and player; which game was in front last |
| `play.rs` | starting, resuming, closing and coming back |
| `people.rs`, `looks.rs`, `lang.rs` | profiles; themes, colours and patterns; languages, clock and date |
| `friends.rs`, `tube.rs` | Steam friends; finding VacuumTube |
| `scene.rs`, `screens.rs` | state and time to quads and text |
| `render.rs`, `shader.wgsl` | draws them with wgpu |
| `images.rs`, `brands.rs` | decodes pictures on worker threads; service logos |
| `library.rs`, `apps.rs`, `art.rs` | games; installed apps and their icons; artwork and Steam's answers |
| `media.rs` | what is playing, and the volume |
| `pad.rs`, `input.rs` | what controller buttons mean; reading controllers |
| `osk.rs`, `picker.rs` | the on-screen keyboard; choosing artwork from SteamGridDB |
| `pace.rs`, `times.rs` | frame timing; how long starting takes |
| `audio.rs`, `platform.rs`, `main.rs` | sounds, Windows calls, window |

## Credits

- [DashX360](https://github.com/ZivvoZ/dashx360) by zivvoz: the layout, timings and focus rules followed here.
- [VacuumTube](https://github.com/shy1132/VacuumTube) by shy1132, MIT licence: YouTube.
- [Simple Icons](https://simpleicons.org), CC0: the logos of services.
- [Tabler Icons](https://tabler.io/icons), MIT licence, copyright (c) 2020-2026 Paweł Kuna: the Disney+ logo.
- Sounds: [KDE Ocean](https://invent.kde.org/plasma/ocean-sound-theme) (CC BY-SA 4.0), [Ubuntu Yaru](https://github.com/ubuntu/yaru) (CC BY-SA 4.0) and Android (Apache 2.0).
- Artwork from Steam and [SteamGridDB](https://www.steamgriddb.com), and gamer pictures from Xbox and Steam, downloaded on your PC.
- [x360db](https://github.com/xenia-manager/x360db): the numbers of Xbox 360 games, used to find their gamer pictures.

RX360's own code is under the [MIT licence](LICENSE). The sounds, logos and other work above keep their own
licences.

The full notices are in [THIRD-PARTY.md](THIRD-PARTY.md). Names and logos belong to their owners. RX360 is
not connected with Microsoft, Xbox, Valve, Google or any of the services on its tiles.
