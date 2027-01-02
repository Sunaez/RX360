# RX360

A fast launcher for your PC games and apps in the style of the Xbox 360 Metro dashboard, written in Rust. It works
with a controller, has a Guide that opens over games, and runs at the full refresh rate of your screen. It also plays
your Xbox 360 games, with [Xenia](#xbox-360-games), your PS2 games, with [PCSX2](#ps2-games), and your PS3 games, with
[RPCS3](#ps3-games).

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
| Update it | choose Install it for me when RX360 says there is a newer version, or go to Settings > System > Check for updates |
| Uninstall it | Settings > System > Uninstall RX360, or Windows Settings > Apps > Installed apps |

RX360 looks for a newer version on GitHub each time it is started, and when the dashboard is opened again an hour
or more after the last look. It asks before it installs anything, and can also open the page where you get it. You can turn this off
under Settings > System > Check automatically. Your shortcuts and settings stay. To go back to an older version,
uninstall first, because the installer refuses to replace a newer one.

Uninstalling keeps your settings, pins and pictures. To remove them too, delete the folder `%APPDATA%\RX360`.

If you used `rx360.exe` on its own before, your settings are found by the installed one. Delete the old file, and if
RX360 started with Windows, open the installed one and answer its question about that.

### Is it safe?

The files are not signed, because that needs a paid certificate, so Windows does not know who made them and may
warn about them. Version 0.6.1 was stopped by Microsoft Defender as `Behavior:Win32/Execution.A!ml`, which is a
guess by a computer model from what a program does. Versions from 0.6.2 on do not do the things most like it:

- It downloads a program and runs an installer **only after you choose Install it for me**: for a newer RX360, and for Xenia, PCSX2 and
  RPCS3. For YouTube and Liner it only opens their download pages, and you install them yourself. What it gets comes from their own pages on GitHub over a secure connection, and is checked against the
  checksum published there. RX360 never starts hidden commands.
- It **never changes what starts with Windows** unless you say so, and then only through the ordinary list
  of startup apps in Task Manager.
- It does not read Windows' record of the programs you open, and does not make up key presses.
- The installer only copies the program and makes the shortcuts.
- Xenia, PCSX2 and RPCS3 are not made or checked by RX360. They run with your user's rights, and only when you play a game
  for their console. RX360 looks for them by name in your downloads and a few other folders, and asks before it uses or installs one.
- It ends another program only if you choose "End it now", after that program did not close when asked.
- It turns off or restarts the PC only if you choose that in the power menu and confirm it.
- It does not ask for administrator rights, and takes the controller and DirectX 12 libraries only from the
  Windows folder.

**Microsoft Defender may still show an alert.** It sometimes takes RX360 for malware: on download, or around the time that it installs
something. Names that end in `!ml` are guesses by a computer model. We have seen them for several versions, on some PCs and not on
others, and cannot promise that they stop. If you would rather not risk it, choose Open the download page wherever RX360 offers to
install something, and get it yourself.

What it does do: read which games and apps are installed and which windows are open, listen for the controller
and Ctrl+Alt+G, start what you choose, and fetch pictures and names from Steam, SteamGridDB, Microsoft and
GitHub over a secure connection. If you add a folder with Xbox 360 games, it reads the files in there to see which
games they are. It looks for their names and settings on GitHub by the game's number and name; the files stay on your PC.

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
| Settings; inside My Games, My Apps or My Pins, search | Start | Ctrl+F | click the search box |
| Guide | Guide button, or Back + Start | Home, Ctrl+Alt+G | |
| Power options | hold the Guide button, or Back + Start | Guide > Settings > Power | Guide > Settings > Power |
| Frame rate display | | F3 | |

On the row of tabs, hold the stick left or right to run along it, and press A or Down to go in. Going
right past the last tile enters the next tab at its left edge, and going left does the opposite.

In a list, LB, RB and the right stick jump a few along, and LT and RT jump to the previous or next letter.

The dashboard starts on the large tile, so A plays on, or goes back to what is open. What the buttons do is at the
bottom of every screen, in the same order everywhere.

The on-screen keyboard is in the style of the Xbox 360, with the letters in the middle and the keys that have a
button of their own at the sides. The button is on the key: press the left stick for capitals, LT or RT for symbols, X for
backspace, Y for a space and Start when you are done. They can be chosen and pressed with A like any other key. A real
keyboard types into the same box.

Up to four Xbox 360 or other XInput controllers work at once, plugged in at any time. Use a PlayStation controller
with a program that makes it an Xbox one for Windows. Without an Xbox one, up to eight PlayStation, Switch and other
controllers work as they are.

The Guide shows the battery of the controller next to the ring of light, as Windows knows it: three green bars from 90%, three
white ones from 70%, two from 30%, and one red bar below that, which flashes below 10%. A lightning bolt is over the bars only
while it charges, and alone if the controller is on a cable and nobody knows how full it is. If two of the same model are on
Bluetooth and one is fuller, neither has a battery, because Windows does not say which is which.

To Windows, a controller with its own receiver in a USB port is on a cable and always full, which is not true. So RX360 shows
no battery for those, apart from the GameSir Cyclone 2, which it asks itself.

A DualSense, DualSense Edge or DualShock 4 that [WinSenseController](https://github.com/Sunaez/WinSense-Controller) makes into an
Xbox one also shows its battery, on a cable and on Bluetooth. RX360 asks that program for it, and nothing has to be set there. With
several of them, they only have a battery while all are as full, as that program does not say which player each of them is.

## Games, apps and pins

- **Home** shows what you opened last, games and apps together. Only what you open from RX360 counts for apps. The large
  tile is for what you are using: the game or app that was in front last, for as long as it is open, wherever you opened it.
- On **Video** and **Music** the large tile is the service you used last, and the one that was there takes its place. While
  something plays, Music shows the song with its cover, on the tile of the service that plays it. X on that tile has
  Pause, Next Song and Previous Song. Windows only says that a song is in a browser, not on which website: if one website is
  open from RX360 it is taken for that one, and otherwise it is on the large tile, and A goes to that browser.
- **Apps** shows the apps you opened last, without those that have a tile there anyway. Everything of Steam is behind its
  one tile: the store, downloads, screenshots, news and its settings.
- Tiles that have nothing to show yet offer something, such as Add a Game or Game Store.
- **My Games**, **My Apps** and **My Pins** have three menus under the heading: Sort by; Show me, which
  filters by genre or by where the game comes from; and View, which is one row of large covers or a grid.
  Each of the three remembers its own. Genres come from Steam.
- **Search** is above the menus: press Start, type a part of the name, and press Start again. B shows everything again.
- Under a row of covers is what there is to know about the selected one: what kind of game it is, when you last played it,
  and how many achievements you have. Under a grid are its whole name and when you last played it.
- Games from **Steam, Epic Games, GOG and the EA app** are found by themselves. RX360 only reads which ones are installed;
  Epic's and EA's own programs start theirs, and GOG's start without another program. If you had added one yourself, yours
  stays.
- **X shows details**: where it comes from, what it is, and Play Now or Open, Pin, Change Artwork, Remove from
  Recent, Hide, and for Steam games the store page, achievements, properties and folder.
- **Add a game** or **Add an app**, next to the menus, takes any installed app or any program you browse for.
- My Apps lists what the Start menu lists, with the apps' own icons.
- **Use another app**: on a music, video or app tile press X, then Use Another App Here, and pick any
  installed app. The same screen can put the original back. Those you had in place of the Steam tiles that were in Apps
  before 0.9.1 are still there.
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

## Xbox 360 games

Xbox 360 games are in My Games like all others, and start with one press of A. They are played with
[Xenia Canary](https://github.com/xenia-canary/xenia-canary), a free program by other people that
RX360 can install for you. RX360 has no games and does not help to find any: use copies of your own discs and downloads.

1. **Say where they are**: Add a game > Xbox 360 games, or Settings > Xbox 360 > Folders with games. ISO files, folders
   with a `default.xex`, downloads of the console, and ZAR archives work. Names, covers and pictures come by themselves.
2. **Press A on a game.** The first time, RX360 looks for Xenia on your PC. If it is not there, RX360 can install it. Or
   get the file for Windows from [Xenia's download page](https://github.com/xenia-canary/xenia-canary/releases/latest), unpack it
   into a folder that can stay, and go back to RX360, which finds it. Your Xbox 360 profile is made by itself, so there is nothing else to fill in.
3. From then on, A starts the game at once.

- **One profile.** Everyone with a profile in RX360 gets an Xbox 360 profile to match, with the same name if it is
  allowed as a gamertag, and with saved games of their own. It is only on this PC: there is no account or password. It
  starts without achievements or gamerscore, like any new one. If you change your name, the gamertag follows, unless you
  chose another one under Settings > Xbox 360. RX360 only asks which profile to use if Xenia has some that nobody here
  has.
- **Everyone on their own controller.** Whoever is signed in on a controller is signed in on it in the game too, with
  their own saved games and achievements: controller 1 is the first player of the console, and so on up to 4. Sign in
  before the game starts, or when the game asks. A guest has to sign in to start one. An older Xenia of your
  own may only take one profile, which is then that of whoever starts the game.
- **Signing in during a game.** When a game asks someone to sign in, RX360 stops it and shows a card for each profile
  here, with its picture, and one with a plus for a new profile. The ring at the top lights the arc of the controller it is
  for, and a ring on a card that of the controller that person is signed in on already. A game for more players asks about
  each controller that nobody is signed in on. RX360 then fills in Xenia's own window, which is behind it, and the game goes on. B or the Guide button
  cancels. Some games then ask again at once: the cards come back, and the Guide button opens the Guide, to go Home or close
  the game. If it does not work, Xenia's window is still there to use with a mouse or keyboard. To hear a game ask,
  Xenia has to report much more than usual. If a game runs slower because of that, turn off Settings > Xbox 360 > Ask who
  is playing like the Guide.
- **Optimised settings.** For each game, RX360 uses what
  [A1eNaz's list](https://github.com/A1eNaz/Xenia-Game-Settings/wiki) says it needs to run well. They are on from the
  start. Turn them off under Settings > Xbox 360, or for one game under X > Xbox 360 Settings, where its page on the list
  is as well.
- **Your own choices** come before those: quality, sharpening, V-Sync, DirectX 12 or Vulkan, and for some games a higher
  frame rate, for all games or for one.
- **Safer settings.** If a game stops right after it started, RX360 offers to try again with settings that are slower
  but work more often. Not every game works in Xenia yet.
- **Updates.** RX360 does not update Xenia by itself. Settings > Xbox 360 > Xenia installs the newest one, or uses one that you
  unpacked. RX360 copies the profiles before that. If games run worse afterwards, Go back to the version before undoes it. Keep the
  old folder if you unpacked it yourself.
- **If Xenia goes missing**, because it was deleted or moved, RX360 looks for it again and otherwise offers to install it. Your saved
  games are not in its folder, so they stay.
- **Your own Xenia.** If you have Xenia Canary set up already, Use my own Xenia plays with that one, its profiles and its
  saved games. RX360 does not change its settings file.

RX360 passes the settings to Xenia each time it starts a game, and writes nothing into Xenia's settings file. So a
choice you take back is really gone, and what you set in Xenia itself stays as it was.

Xenia needs Windows 10 or newer, a processor with AVX, a graphics card with DirectX 12 or Vulkan, and
[Microsoft's Visual C++ Redistributable](https://aka.ms/vc14/vc_redist.x64.exe). RX360 says so if that is missing.
Games start in English the very first time, because Xenia makes the console's settings then, and in your language after that.

Windows 11 opens `.7z` files by itself in its newer versions. Otherwise [7-Zip](https://www.7-zip.org) does, which is free.

## PS2 games

PS2 games work the same way: they are in My Games, and start with one press of A. They are played with
[PCSX2](https://github.com/PCSX2/pcsx2), a free program by other people that you get yourself. RX360
has no games and no BIOS, and does not help to find any: use copies of your own discs and your own console.

1. **Say where they are**: Add a game > PS2 games. Folders you have for Xbox 360 games are looked through as well. ISO,
   CHD, CSO, ZSO, BIN, IMG and MDF files work. Names and covers come by themselves.
2. **Press A on a game.** The first time, RX360 looks for PCSX2 on your PC. If it is not there, RX360 can install it. Or
   get the file for Windows that ends in `.7z` from [PCSX2's download page](https://github.com/PCSX2/pcsx2/releases/latest), unpack
   it, and go back to RX360, which finds it and makes a copy of it for itself. Then it looks for the BIOS of your PS2 on this PC. Only if there is none does it ask for that file. [How to copy
   it](https://pcsx2.net/docs/setup/bios/) from your console is explained by PCSX2.
3. From then on, A starts the game at once.

- **60 fps and widescreen.** Many games have a code for these. Turn them on for all games under Settings > PS2, or for
  one under X > PS2 Settings, where the other codes of a game are too. You can add codes from a file of your own.
- **The same settings as for Xbox 360 games**: optimised ones, quality, sharpening, V-Sync, graphics and safer settings,
  for all games or for one, with a page of notes about each game.
- **Nothing of PCSX2 to click away.** RX360 hides its windows and messages, and says what matters in its own words.
- **Saved games.** Everyone with a profile has memory cards of their own, ready to use. Closing a game waits until it has
  finished saving. Under Settings > PS2 > Saved games you can bring along a card from another PCSX2.
- **Updates.** Settings > PS2 > PCSX2 installs the newest one, or uses one that you unpacked. The version before is kept. Or use your own
  PCSX2 with its settings and saved games, which RX360 leaves as it is.

PCSX2 needs Windows 10 or newer, a processor with SSE 4.1, a graphics card with DirectX 11, 12, OpenGL or Vulkan, and
[Microsoft's Visual C++ Redistributable](https://aka.ms/vc14/vc_redist.x64.exe).

## PS3 games

PS3 games work the same way, with [RPCS3](https://github.com/RPCS3/rpcs3), a free program by other people that RX360
can install for you. RX360 has no games, no keys and nothing of Sony's: use copies of your own discs.

1. **Say where they are**: Add a game > PS3 games. Folders you have for other consoles are looked through as well. A game is a
   folder with `PS3_GAME` in it, or an ISO file. An ISO that is still locked needs the key of your disc beside it, with the
   same name and the ending `.dkey`. [RPCS3's guide](https://rpcs3.net/quickstart) tells how to copy a disc.
2. **Press A on a game.** The first time, RX360 looks for RPCS3 on your PC. If it is not there, RX360 can install it. Or
   get the `.7z` file from [RPCS3's download page](https://github.com/RPCS3/rpcs3-binaries-win/releases/latest), unpack it into a
   folder that can stay, and go back to RX360, which finds it. Then it asks for one file: the console's own software, which Sony gives away. RX360 opens Sony's page, finds the file in your downloads and puts it in place.
3. **The first start of each game takes a few minutes**, while it is made ready for your PC. RX360 shows how far it is, and
   you can stop and go on later. From then on the game starts quickly.

- **60 fps.** Turn it on for every game that has a code for it under Settings > PS3, or for one under X > PS3 Settings, where
  its other codes are too. Some need a certain version of the game: choose its update, a `.pkg` file, in the same place.
- **The same settings as for the other consoles**: optimised ones from RPCS3's own list, quality, sharpening, V-Sync, graphics
  and safer settings, for all games or for one, with how well it runs and a page of notes.
- **Nothing of RPCS3 to click away.** RX360 hides its windows and messages, and says what matters in its own words.
- **Saved games.** Everyone with a profile has their own. Settings > PS3 > Saved games brings some along from another RPCS3.
- **Trophies** are in [Achievements](#achievements), next to those of your other games. RX360 tells you when you unlock one.
- **Updates.** Settings > PS3 > RPCS3 installs the newest one, or uses one that you unpacked. You can go back to the version
  before, as long as you keep its folder if you unpacked it yourself. Or use your own RPCS3 with its settings and saved games, which RX360 leaves as it is.

The PS3 is hard on a PC. RPCS3 needs Windows 10 or newer, a graphics card with Vulkan, and
[Microsoft's Visual C++ Redistributable](https://aka.ms/vc14/vc_redist.x64.exe). A processor with six or more cores is a good
start. Not every game can be played to the end, and RX360 says so before it starts one that is known not to work. Games from
the PlayStation Store are not supported yet.

## YouTube

The YouTube tile opens [VacuumTube](https://github.com/shy1132/VacuumTube), which shows YouTube's
television layout and works with a controller. It is a separate program by shy1132 under the MIT licence.
RX360 does not contain, download or install it. If you do not have it, pressing the tile offers its download page on GitHub.
Choose `VacuumTube-Setup.exe` there, about 240 MB, install it, and press the tile again. You can also choose YouTube's website.

If you have it, RX360 looks for a newer version each time it starts. If there is one, pressing the tile offers the download page
again. You can also keep the one you have, or skip that version. You uninstall it in Windows Settings > Apps.

## Music

**Liner**, **Spotify**, **YouTube Music**, **Apple Music** and **SoundCloud** have tiles. Any of them can be another app: press
X on it and choose Use Another App Here.

[Liner](https://github.com/tryliner/desktop) is a music player with lyrics that plays from YouTube Music. It is a separate
program by the Liner project, free for personal use, and needs a Liner account. If you do not have it, pressing its tile offers
its download page on GitHub. Choose `Liner-Setup` there, about 160 MB, install it, and press the tile again. After that Liner
keeps itself up to date, and you uninstall it in Windows Settings > Apps.
RX360 does not contain it or its logo. Its pages say nothing about working with a controller.

The others open their app if it is installed, and their website in a window of its own if not. X > Get the App opens the page
of Spotify or Apple Music in the Microsoft Store. YouTube Music has no app of its own for Windows.

## Profile

Every profile can have its own Steam account. Its name and picture are used unless you choose others, and the friends
and achievements you see are those of that account. **Settings > Profile > Steam account** links one or unlinks it. The
list has everyone who has signed in to Steam on this PC, so sign in there once if an account is missing. The first
profile starts with the account that Steam is signed in to; the others start without one. Names and pictures are read
from Steam's own files, and from the public Steam profile if they are not there. Without an account, it is your name in
Windows. Steam games always start with the account that Steam itself is signed in to.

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
signing in: your Steam profile, a default one with your Windows name, or a new one. A new one asks for a name, the
country and language that Xbox 360 games are told, and a Steam account, and makes the Xbox 360 profile as well. When there is more than one
profile, it asks who is playing each time it is started or opened again, and nobody is signed in until then. **Auto Sign-In**, in the Guide under
Settings > Profile, signs one profile in without asking. Profiles have no passwords. Removing one moves
its files to `%APPDATA%\RX360\profiles\removed`.

**Everyone has a controller of their own.** You sign in on the controller you choose your profile with, and are on no
other one while that is on. Its Guide button opens your Guide, also over the dashboard of somebody else, which stays the
way it is. Home, or anything else on the dashboard, goes to your own. On a controller nobody has signed in on, the Guide
is that of a guest, with Sign In and Create Profile. A Guide and a dashboard only listen to the controller of whoever
they belong to. The keyboard and the mouse always work, on whatever is there.

- With one profile, or with Auto Sign-In, the first controller that is used is that of whoever is signed in.
- Which controller is whose is forgotten when RX360 is closed. A controller that turns itself off keeps its profile, but if
  more than one was off at a time you sign in again, because Windows does not say which of them is back.

**To take a profile to another PC**, choose Settings > Profile > Save my profile to a file, and on the other PC Add a
profile from a file. The file is in the folder `exports` in the data folder: a ZIP archive with your look, pins, history
and pictures, your saved games and achievements of the Xbox 360, your PS2 memory cards, and your saved PS3 games and trophies. Your Steam and SteamGridDB keys, and tiles that open
another app, are not in it. If the same Xbox 360 profile is on that PC already, RX360 asks whether to use the saved games
from the file, and copies the ones that are there to `xenia\backups` first.

RX360 has short animations of its own when it starts, when someone signs in and when it closes. **A** or **B**
skips the first two, and Settings > Accessibility > Animations makes them faster or turns them off.

In the Guide, **X** signs out, after asking, and only on that controller. Signed out, the Guide offers to sign in or to make a new profile, and
**X** signs in. Signed out, the dashboard has its first look again and shows nothing of whoever was there. An Xbox 360
game that is running is ended when you sign out, as it would go on saving to that profile, also if
others play it too; RX360 says so first. Other games stay open. **Y** goes to Home. At the top of the Guide is a ring
of light, as in the [notifications](#notifications), and the arc of the controller you are using is lit: Xbox
controllers have the number Windows gives them, and others, which only work without an Xbox one, get the next free one,
up to 8.

Steam is asked with your Steam number and the app numbers of your games. Microsoft
only sees which pictures are fetched.

## Friends

The Social tab and the Guide show which of your Steam friends are online and what they are playing. Steam
only tells this to programs with a key, so you need your own, which is free: open Friends, press A to open
Steam's key page, register one, copy it, then press X. The profile needs a Steam account, linked under Settings >
Profile. One key does for everyone on this PC, but Steam only shows it the friends of whoever registered it and of those
whose friends list is public. The key is sent only to Steam, and kept [encrypted](#files).

## Notifications

When something happens, a small bubble opens at the bottom of the screen, plays a sound and closes again, like on the
console:

- a controller is connected, disconnected or low on battery. The ring of light has four arcs, as on the
  console, and the one of that controller is lit. With more than four controllers it has eight, and players 1 to 4 stay in
  the same quarters.
- a player unlocks an **achievement in an Xbox 360 game**, with its name and gamerscore. The arc of that player is lit:
  Xenia can have four players signed in, each with a profile of their own. RX360 looks for new ones every five
  seconds while you play. Xenia's own message is turned off meanwhile, so that you do not get two. Steam shows those of
  its games itself.

They wait for each other, so none is missed. Over a game they are in a small window that takes neither the focus nor
clicks. Nothing can be shown over a game in exclusive fullscreen; borderless works, and so does Xenia. With the Guide
open they are shown there. **Settings > Display > Notifications** turns them off, and Xenia then does as its own settings
say.

## Achievements

Open the Guide, go to Profile and choose Achievements. All your installed Steam games are there, and the Xbox 360 and PS3
games you have played, the last played first, with how many achievements you have in each. Choose a game to see them. You can also press X on a game and choose
Achievements. Those on Steam use the same Steam key as Friends.

A game's achievements are a grid of their pictures, with the words of the one you are on below: what it is for, how many
of all players have it, and when you unlocked it. X changes to a list and back. Yours come first, the newest at the top.
Then come the locked ones, in grey and with a lock, from what most players have to what fewest have. Rare means that
fewer than one player in ten has it. Secret achievements stay secret until you unlock them. Y opens Steam's own page.

To show this, Steam is sent your key, your Steam number and the app numbers of your games. How far along you are is
kept on your PC, so that it is there at once the next time.

Those of **Xbox 360 games** need no key and are sent nowhere: RX360 reads them from the files the games write into your
profile. A game has to be started once before it has any to show. They have their gamerscore, which is only ever what the
games gave you. Xenia keeps the pictures of unlocked ones, so locked ones have a trophy instead.

Those of **PS3 games** are trophies: bronze, silver, gold and platinum, with how many of each you have at the top. They need
no account and are sent nowhere, and everyone with a profile has their own. They stay on this PC and do not go to your
PlayStation account. RX360 only reads what RPCS3 writes down. Most games can show theirs before you play them, but a
locked ISO file has to be started once. Some of the first PS3 games have none.

## Starting with Windows

Both are in Settings > Start-Up, and off at first.

- **Start with Windows** waits in the background, so that the Guide button opens the Guide over whatever
  you are doing. Closing the dashboard's window leaves this running; Settings > Turn Off Launcher ends it.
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

- **Return to Game** is the first row while a game is open, so the Guide button and A are enough. It goes back to the
  game you were in last, even if you have opened other programs since or minimised it. Its name is on the row.
- **Music** shows what is playing with its cover, how far along it is, previous, play and next, and the
  volume. It works with players that tell Windows what they play, such as Spotify and most browsers. If two play at once, it
  is the one for music.
- Over a game, use Ctrl+Alt+G, or the Guide button or Back + Start on an Xbox controller. Other
  controllers can open it only while the launcher is in front.
- RX360 listens to the controllers only while it is in front, and asks Windows about that before every press. Behind another
  program nothing but the Guide button, or Back + Start, does anything.
- A game or app you go to comes to the front once you let go of the button, so that it does not take it for its own.
- Games listen to the controllers even when they are not in front. So an Xbox 360 game stands still while the Guide or the
  dashboard is used, for everyone who plays it, and goes on when you go back to it. Settings > Launching > Pause behind
  the Guide does the same for all games, or for none. Games played online may drop the connection, and some with
  protection against cheating cannot be paused. Apps are never paused.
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
- **Turn Off Controller** turns off the wireless Xbox controller you opened the menu with. Windows has no official way to do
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

- This sends Steam the app numbers of your Steam games, and the titles of games you added or have from other stores.
  Turn it off with Settings > Games & Apps > Download artwork.
- **SteamGridDB** covers games and apps Steam does not sell. Press Y on one in a list, or choose Change
  Artwork in its details, to search and pick a cover. X there changes to the wide picture for the dashboard
  tiles, then the background. A picture you pick always wins.
- SteamGridDB needs your own free key. The first time, press A to open its website, sign in, make a key,
  copy it, then press X in the launcher. From then on it also fills in whatever Steam lacks, by itself,
  when it is sure of the game. The key is kept [encrypted](#files).
- A game you added gets Steam's artwork only if Steam sells one with the same title, give or take an
  ending such as "Remastered". For the rest, use SteamGridDB, or set `cover` and `wide` in `games.json`.
- Games with nothing found are tried again after a week, or straight away with Settings >
  Games & Apps > Look for games and apps again.

## Settings

| Menu | What is in it |
|---|---|
| Personalise | theme, background, pattern, colours, tile style, corners, gaps, what is selected, names, colours of the Guide |
| Profile | gamer picture, name, Steam account, Steam friends, switching profile |
| Sounds | style, volume, on or off, your own sounds |
| Display | full screen, which screen, clock, date, button names, first tab, notifications, frame rate |
| Language | language, adding one |
| Accessibility | text size, high contrast, animations |
| Games & Apps | artwork, SteamGridDB key, adding games and apps, hidden ones, history, looking again |
| Xbox 360 | folders with games, Xenia and its version, your profile in games, optimised settings, quality |
| PS2 | folders with games, PCSX2 and its version, BIOS, memory cards, 60 fps, widescreen, quality |
| PS3 | folders with games, RPCS3 and its version, the file from Sony, saved games, 60 fps, quality |
| Launching | launch screen, whether it hides and comes back, websites |
| Start-Up | starting with Windows |
| System | data folder, version, log, report |

**Themes** set everything in Personalise at once. Save as my theme writes yours to `%APPDATA%\RX360\themes` as a
small file, and files from others work when you put them there.
There are 35 to start from, from the look of the Xbox 360 and Windows Phone to the glossy skies, bubbles and light of
Metro Aero and Frutiger Aero, and some with flowers and leaves.

**Languages** are English, Spanish, French, German, Italian and Brazilian Portuguese. The translations have not been
checked by native speakers yet, so corrections are welcome. Add a language opens a folder with a note on how to make
one, or how to change a text.

**Tiles** can be a gradient, flat, glossy or glass. Glossy ones have the curved shine of the late 2000s. Glass bends
and blurs what is behind the tiles, like a thick piece of glass with light on its edges.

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
- `settings.json` holds the settings, `xbox.json` those for Xbox 360 games, `ps2.json` those for PS2 games and
  `ps3.json` those for PS3 games.
- `keys.json` holds your Steam and SteamGridDB keys, once for all profiles. Windows encrypts them so that only your account
  on this PC can read them; on another PC, paste them again.
- `xenia` holds everything about Xbox 360 games: **your saved games in `data\content`**, copies
  of the profiles in `backups`, and names and pages in `cache`, which can be deleted at any time.
- `pcsx2` holds everything about PS2 games: the copy of PCSX2 that is played with in `builds`, **your memory cards in `data\memcards`**, copies of them in
  `backups`, and the rest in `data`.
- `rpcs3` holds everything about PS3 games: **your saved games in `data\dev_hdd0\home`**, copies of
  them in `backups`, and what games were made ready with in `cache`, which can be deleted but then takes time again.
- Versions of Xenia and RPCS3 that RX360 installed are in `builds` there.
- `exports` holds the profiles you saved to a file.
- `logs` holds what RX360 did and what went wrong, see below.

If `games.json` or `apps.json` has a mistake in it, RX360 says which line and leaves the file as it is. A damaged
`settings.json`, `profiles.json`, `library.json` or `xbox.json` is renamed, for example to `settings-damaged.json`, so that it
is not written over.
- `start-up.txt` tells how long the last start took, step by step.

Use Settings > Games & Apps > Look for games and apps again after changing games or pictures. Restart after changing the other files.

### If something goes wrong

`logs\rx360.log` (Settings > System > Open the log folder) says what RX360 did. Each line has the same shape: the time in
UTC, how serious it is, which part it is about, what happened, and the facts by name:

```
2026-12-28T23:15:29.740Z WARN  xbox.play     "the game ended early or with an error" game=xenia:4D5307E6 process=2613 code=0x00000003 seconds=4 errors=1
```

`ERROR` is something you asked for that did not happen, and `WARN` something RX360 found a way around. When a game stops
early, the last errors of Xenia itself follow under `xenia.log`; its whole log is `xenia\xenia.log`. A new file is started
at 1 MB, and four older ones are kept. Start `rx360.exe --debug` to also have every setting and every file that was looked at.

**Settings > System > Make a report** puts the version, the settings and the ends of both logs into `logs\report.txt`, for a
question or [an issue](https://github.com/Sunaez/RX360/issues). Keys, names, the numbers of Xbox 360 profiles and
the name of your Windows account are left out, but the names of games and folders are in it, so read it first. It is not sent anywhere.

## Building

On Windows, with Rust installed: `cargo build --release`.

From Linux: `rustup target add x86_64-pc-windows-gnu`, install mingw-w64, then
`cargo build --release --target x86_64-pc-windows-gnu`.

The installer is made on Linux, with `wixl` and `msitools`: `installer/build.sh rx360.exe RX360.msi`.

`cargo test` runs the tests. Some more need the network or files, and are run by name with `-- --ignored`: `the_real_ones`
finds Xenia, PCSX2 and RPCS3 in your downloads, installs the newest ones, and checks that RX360 still understands them, which is worth doing before a release. `rx360 --shot out.png "rb rb"` draws a scene to a file without a window,
and `rx360 --bench 540` times frames against a 540 Hz screen.

### Making a release

[The workflow](.github/workflows/build.yml) tests every change, and tries the installer on Windows. **Every push to
`main` that passes is released as a new version**, which installed copies then offer as an update. The number is the
next one after the newest release, such as 0.8.3 after 0.8.2. To skip ahead, say to 0.9.0, raise the version in
`Cargo.toml` and run `cargo build` so that `Cargo.lock` follows.

The release notes are the section of `CHANGELOG.md` with that number. Without one, they are the messages of the
commits since the last release. Put `[skip ci]` in the last commit message to push without releasing.

Nothing is released if starting takes over 25% longer than in the last release, measured twice on the same machine.

[Another workflow](.github/workflows/audit.yml) looks every week, and whenever `Cargo.lock` changes, for libraries with
[known security problems](https://rustsec.org). Dependabot asks to update libraries and actions with pull requests.
Merging one of them releases a new version like any other change.

## Code

| File | Does |
|---|---|
| `state.rs` | tabs, focus, settings; input in, effects out |
| `shelf.rs`, `lists.rs` | My Games, My Apps, My Pins and details; choosing an app, questions |
| `settings.rs`, `gamer.rs` | the settings menus; choosing a gamer picture |
| `guide.rs`, `recall.rs` | the Guide's sections, rows and player; which game was in front last |
| `play.rs` | starting, resuming, closing and coming back |
| `people.rs`, `looks.rs`, `lang.rs` | profiles; themes, colours and patterns; languages, clock and date |
| `seats.rs` | which controller is whose |
| `joining.rs` | asking who is playing when an Xbox 360 game wants to know |
| `accounts.rs` | whose Steam account it is, and the form for a new profile |
| `pack.rs` | a profile as one file, for another PC |
| `friends.rs` | Steam friends |
| `tube.rs`, `liner.rs` | YouTube through VacuumTube; Liner |
| `scene.rs`, `screens.rs` | state and time to quads and text |
| `render.rs`, `common.wgsl`, `shader.wgsl`, `pattern.wgsl` | draws them with wgpu; the patterns behind them have a shader of their own |
| `images.rs`, `brands.rs` | decodes pictures on worker threads; service logos |
| `library.rs`, `stores.rs` | Steam's games and the user's own, and saving; those from Epic, GOG and EA |
| `apps.rs`, `art.rs` | installed apps and their icons; artwork and Steam's answers |
| `saver.rs`, `keys.rs` | saving on a thread of its own; the encrypted keys |
| `media.rs` | what is playing, and the volume |
| `pad.rs`, `input.rs` | what controller buttons mean; reading controllers |
| `notice.rs` | messages and notifications, one after the other |
| `osk.rs`, `picker.rs` | the on-screen keyboard; choosing artwork from SteamGridDB |
| `pace.rs`, `times.rs` | frame timing; how long starting takes |
| `log.rs`, `report.rs` | what happened, one line at a time; one file with what helps to find a mistake |
| `xbox/title.rs`, `xbox/library.rs`, `xbox/names.rs` | what a file with an Xbox 360 game says about itself; the list of games; their names |
| `xbox/config.rs`, `xbox/wiki.rs`, `xbox/pages.rs` | which settings a game is started with; reading A1eNaz's list |
| `xbox/profile.rs`, `xbox/xenia.rs` | making Xbox 360 profiles; finding and using Xenia |
| `xbox/signin.rs` | hearing a game ask who is playing, and filling in Xenia's window for that |
| `xbox/gpd.rs` | the achievements that Xbox 360 games write down |
| `xbox/menu.rs`, `xbox/work.rs` | the questions and menus for these games; the slow parts, on other threads |
| `ps2/disc.rs`, `ps2/library.rs`, `ps2/names.rs` | which game is on a disc; the list of games; their names |
| `ps2/bios.rs`, `ps2/card.rs`, `ps2/codes.rs` | finding the BIOS; memory cards; 60 fps and other codes |
| `ps2/config.rs`, `ps2/pcsx2.rs` | the settings PCSX2 is started with; finding and using it |
| `ps2/menu.rs`, `ps2/work.rs` | the questions and menus for these games; the slow parts, on other threads |
| `ps3/disc.rs`, `ps3/library.rs`, `ps3/sony.rs` | which game is on a disc; the list of games; the file from Sony, and updates |
| `ps3/codes.rs`, `ps3/lists.rs` | 60 fps and other codes; what RPCS3's people know about each game |
| `ps3/config.rs`, `ps3/rpcs3.rs` | the settings RPCS3 is started with; finding and using it |
| `ps3/menu.rs`, `ps3/work.rs` | the questions and menus for these games; the slow parts, on other threads |
| `emu/own.rs`, `emu/get.rs` | finding or installing an emulator, or opening its page; getting a program from GitHub |
| `emu/files.rs`, `emu/cover.rs` | copying saved games; hiding windows and messages of an emulator |
| `audio.rs`, `platform.rs`, `main.rs` | sounds, Windows calls, window |

## Credits

- [DashX360](https://github.com/ZivvoZ/dashx360) by zivvoz: the layout, timings and focus rules followed here.
- [VacuumTube](https://github.com/shy1132/VacuumTube) by shy1132, MIT licence: YouTube. You
  download it yourself if you want it.
- [Liner](https://github.com/tryliner/desktop) by the Liner project, free for personal use under a licence of its own: music.
  You download it yourself if you want it.
- [Simple Icons](https://simpleicons.org), CC0: the logos of services.
- [Tabler Icons](https://tabler.io/icons), MIT licence, copyright (c) 2020-2026 Paweł Kuna: the Disney+ logo.
- Sounds: [KDE Ocean](https://invent.kde.org/plasma/ocean-sound-theme) (CC BY-SA 4.0), [Ubuntu Yaru](https://github.com/ubuntu/yaru) (CC BY-SA 4.0) and Android (Apache 2.0).
- Artwork from Steam and [SteamGridDB](https://www.steamgriddb.com), and gamer pictures from Xbox and Steam, downloaded on your PC.
- [Xenia Canary](https://github.com/xenia-canary/xenia-canary) by the Xenia project, BSD licence: playing Xbox 360 games. It
  is downloaded on your PC if you want it.
- [Xenia-Game-Settings](https://github.com/A1eNaz/Xenia-Game-Settings) by A1eNaz and contributors: the optimised settings,
  read from its wiki on your PC.
- [x360db](https://github.com/xenia-manager/x360db): the numbers, names and pictures of Xbox 360 games, and their gamer pictures.
- [PCSX2](https://github.com/PCSX2/pcsx2) by the PCSX2 team, GPL 3.0 or later: playing PS2 games. It is downloaded on your PC
  if you want it.
- [ps2-covers](https://github.com/xlenore/ps2-covers) by xlenore and contributors: pictures of PS2 games.
- [RPCS3](https://github.com/RPCS3/rpcs3) by the RPCS3 team, GPL 2.0: playing PS3 games, with its lists of settings, codes and
  tested games. It is downloaded on your PC if you want it.
- [GameTDB](https://www.gametdb.com) and its contributors: pictures of PS3 games.

RX360's own code is under the [MIT licence](LICENSE). The sounds, logos and other work above keep their own
licences.

The full notices are in [THIRD-PARTY.md](THIRD-PARTY.md). Names and logos belong to their owners. RX360 is
not connected with Microsoft, Xbox, Valve, Google or any of the services on its tiles.
