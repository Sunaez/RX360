# Changes

What is under a version here is what its release says on GitHub. A version without a section here lists its commits
there instead.

## 0.9.6

- **The dashboard is silent once you exit it.** With no other window open, Windows left the keyboard and the controller with the
  dashboard that was hidden. So it went on moving and making sounds until you clicked on something. It now gives them to the desktop.
- **The battery of a DualSense, DualSense Edge or DualShock 4** is in the Guide if you use it with
  [WinSenseController](https://github.com/Sunaez/WinSense-Controller). Nothing has to be set for that.
- **You decide how an emulator gets on your PC.** For Xenia, PCSX2, RPCS3 and a newer RX360 there are always two ways: Install it
  for me, or Open the download page and get it yourself. RX360 finds an emulator that you unpacked. RX360 is not signed, so
  Microsoft Defender may show an alert or block it when it installs something, and now it says so before you choose.
- **You install YouTube and Liner yourself.** Their tiles open the download page in your browser, also for a newer VacuumTube.
  Microsoft Defender often took RX360 for malware when it ran their installers. What you have installed keeps working.
- **Emulators are no longer updated by themselves.** Choose Xenia, PCSX2 or RPCS3 in the settings to install the newest one. Your
  saved games and settings stay where they are.
- **An app that you uninstalled while RX360 was open** no longer ends in "error 2". YouTube and Liner offer their download
  page again. If you have pinned or added another app that is gone, RX360 asks whether to take it off the dashboard.

## 0.9.5

- **The time of a song in the Guide no longer jumps** back and forth between two seconds. It goes as fast as the clock.
- **The song that plays is always on the dashboard.** It stays while the next one loads, and no longer goes back and forth
  between two players. RX360 also keeps up with it while you use another program next to it. A song from a browser has the large
  tile also if Liner is not installed, and goes to the tile of its website if the title of the window tells which one it is. A
  song that is paused stays on the tile of its service, which says so.
- **The battery of a controller is only full and charging if it is.** Windows says that of every controller that has its own
  receiver in a USB port. RX360 shows no battery for those now, as nobody knows it. It asks the GameSir Cyclone 2 itself.
- **Going back to a game or app no longer presses something in it.** It came to the front while A was still down, and took that
  for its own. RX360 now waits until you let go of the button, for everything it opens or goes back to.

## 0.9.4

- **Every press of the Guide button counts**, however fast they come. Those within a third of a second of the last one, and
  those while the Guide closed, did nothing. Now the Guide turns round where it is and opens again.
- **The first press after a while counts sooner.** RX360 looked at a controller that had been lying still for 20 seconds every
  15 milliseconds. Now it does so every 8, which is as often as the controller says anything. While a game is in front, it
  does so only for three seconds after the Guide button, and otherwise every 30 as before.
- **The newest version of wgpu**, 31, draws RX360. Everything looks the same as before.

## 0.9.3

Everything new since 0.9.0 in one version. The program is the same as 0.9.2, and the README has new pictures. More about each
is under 0.9.2 and 0.9.1 in [CHANGELOG.md](https://github.com/Sunaez/RX360/blob/main/CHANGELOG.md).

- **One press, one program.** RX360 only listens to the controller while it is in front. The Guide button still works everywhere.
- **The battery of the controller** is in the Guide, next to the ring of light, with a lightning bolt on a cable.
- **The on-screen keyboard is in the style of the Xbox 360**, with the button for Caps, Backspace, Space and Done on its key.
- **YouTube and Liner install themselves** after you say yes, and RX360 updates VacuumTube for you when you choose Update now.
- **Music** has Liner, Spotify, YouTube Music, Apple Music and SoundCloud, and shows what is playing, with Pause and Next Song.
- **Home shows what you are using** on the large tile, and the dashboard starts there, so A goes back to it.
- **Closer to the Xbox 360**: every section has the same size and place, a frame is around what is selected, and the text and
  the buttons at the bottom are larger.

## 0.9.2

- **The battery of every controller** is next to the ring of light in the Guide. It reads from Windows, so that one on
  Bluetooth has it too, if Windows knows how full it is.
- It has three green bars from 90%, three from 70%, two from 30%, and one red bar below that, which flashes below 10%.
- A controller on a cable has a lightning bolt in its battery, over the bars if it tells how full it is.

## 0.9.1

- **RX360 only listens to the controller while it is in front.** It went by what Windows had told it last, and when that
  was missing or late, a press moved both RX360 and the program in front. Now it asks Windows before every press. The Guide
  button, or Back + Start, still opens the Guide over everything.
- **The large tile on Home shows what you are using**: the game or app that was in front last, for as long as it is open, also
  if it was not opened from RX360. A goes back to it.
- **The on-screen keyboard is in the style of the Xbox 360.** The letters are in the middle, and Caps, Symbols, Backspace,
  Space and Done are at the sides, each with its button on it: the left stick, LT, X, Y and Start. All of them can be
  pressed with A as well. The buttons go by the names of the controller you chose in Settings > Display.
- **Every section has the same size and place**, so nothing moves or shrinks on the way from one to the next. The name, the
  clock and the buttons at the bottom line up with the tiles, and on full pages with the page.
- **The dashboard starts on what you played last**, so A plays on. If nothing was played yet, it starts on My Games.
- **A frame is around what is selected**, as well as it growing. Settings > Personalise > What is selected has the other
  choices. If that was on Grows, the frame is added once, as that is what everyone had until now.
- **The buttons at the bottom are larger**, in the same order everywhere, and further from the edge, where a television may
  cut them off. LB, RB and Start are shown too.
- **Return to Game is the first row of the Guide** while a game is open, so the Guide button and A go back to it. The game is
  not in the list again below.
- **RX360 gets YouTube for you again.** If you do not have VacuumTube, the free program by shy1132 that the YouTube tile needs,
  choose Get YouTube, and RX360 downloads it from its own page on GitHub, checks it, installs it and opens it. The tile shows
  how far it is. Updates work the same way: choose Update now. Nothing is got or updated without asking, or while it is open.
- **Liner is in Music.** It is a music player with lyrics, by other people, that plays from YouTube Music and needs a free
  account. Choose Get Liner on its tile, and RX360 downloads it from its own page on GitHub, checks it, installs it and opens
  it. Spotify, YouTube Music, Apple Music and SoundCloud are next to it. Tidal and Bandcamp are gone. An app that you had put in
  place of one of those is kept, in Apps.
- **Music shows what is playing now**, with its cover, on the tile of the service that plays it, also if that is a website.
  If something else plays it, such as a browser, A goes there.
- **Pause, Next Song and Previous Song** are in the details of what is playing: press X on it. Spotify and Apple Music have
  Get the App there, which opens their page in the Microsoft Store.
- **The large tile on Video and Music is the service you used last.** The one that was there takes its place, and the rest
  stays where it is.
- **One tile for Steam in Apps** has the store, downloads, screenshots, news and settings. Its other tiles are for the apps
  you opened last. Apps that you had put in place of a Steam tile are kept.
- **Language has a tile of its own in Settings**, and Exit is called Turn Off Launcher, as in the Guide. It is no longer in
  System as well.
- **Tiles with nothing to show offer something**: Add a Game, Games & Apps, Game Store or Look Again.
- **The whole name of the selected game is under the grid**, with when you last played it.
- **Easier to read from a sofa.** No text is under 16 high any more, and names are 20. Yellow, orange, green and light blue
  tiles are darker, so that white shows on them. Long names go on over two lines, and the Running sign no longer covers logos.

## 0.9.0

- **PS2 games.** Add a folder with your own games under Add a game > PS2 games, or keep them next to your Xbox 360 games,
  and they are in My Games with their names and covers. Press A to play. The first time, RX360 gets PCSX2, a free program
  by other people, and finds the BIOS of your PS2 if it is on this PC. If not, it asks for that one file, once.
- **60 fps and widescreen** for each PS2 game that has a code for it, for one game or for all. Codes from a file of yours
  can be added, and turned on one by one.
- Settings > PS2 and X > PS2 Settings have the choices that Xbox 360 games have: optimised settings, quality, sharpening,
  V-Sync, graphics, safer settings, notes about a game, updates and going back, or a PCSX2 of your own.
- **PCSX2 stays out of sight.** Its windows and messages are hidden, and RX360 says what they mean in its own words.
- Everyone who has a profile has PS2 memory cards of their own, ready to use. They go along when you save your profile to
  a file. Closing a game waits until it has finished saving.
- **PS3 games**, in the same way: Add a game > PS3 games, press A, and RX360 gets RPCS3, a free program by other people. The
  one file it needs is free on Sony's page. RX360 opens that page, finds the file in your downloads and does the rest.
- The first start of a PS3 game takes a few minutes, and RX360 shows how far it is. You can stop, and go on later.
- Settings > PS3 and X > PS3 Settings have the same choices, with **60 fps** and other codes from RPCS3's list, updates for a
  game, and how well it runs. RX360 says so before it starts one that does not work yet, or a copy without its key.
- Saved PS3 games are those of whoever plays, and go along with their profile.
- **PS3 trophies** are in Achievements, with their pictures: bronze, silver, gold and platinum. RX360 tells you when you
  unlock one, also over the game. They need no account, and everyone has their own.
- Settings has three rows of tiles now, to make room for both.

## 0.8.8

- **Everyone has a controller of their own.** Sign in with your controller, and its Guide button opens your Guide. On a
  controller nobody has signed in on, it offers to sign in or to make a profile. A profile is only ever on one controller,
  and all of this is forgotten when RX360 is closed.
- **Everyone has a dashboard of their own.** Your Guide opens over whatever is there, and Home goes to your dashboard.
  Only your controller works in your Guide and on your dashboard. The keyboard always does.
- **Xbox 360 games stand still behind the Guide and the dashboard**, as they went on listening to the controllers. Settings
  > Launching > Pause behind the Guide does that for all games, or for none.
- **Xbox 360 games know everyone who is signed in**, each on their own controller, with their own saved games and
  achievements. Before, only one profile was signed in, always as the first player.
- **When an Xbox 360 game asks someone to sign in, RX360 asks who it is**, over the game: choose your
  card or make a new profile with your controller, and the game goes on. A game for more players asks about
  each controller in turn. Before, Xenia opened a window of its own, made for a mouse. Settings > Xbox 360 > Ask who is
  playing like the Guide turns it off.
- An Xbox 360 game cannot be started by a guest.
- Signing out ends an Xbox 360 game that you play, also if others play it too.
- With more than one profile, nobody is signed in until someone is chosen. Going back from that question used to open the
  dashboard of whoever was there last.
- PlayStation and Switch controllers are left alone while there is an Xbox one, so that a PlayStation controller that a
  program makes into an Xbox one does not count twice.
- **Notifications like on the console.** A bubble with a ring of light opens at the bottom, also over games, with a sound
  of its own in every sound style. The ring has four arcs, one for each player, and eight with more than four
  controllers. Settings > Display > Notifications turns them off.
- **Achievements in Xbox 360 games are announced** while you play, a few seconds after they are unlocked, with the arc of
  the player who did. Xenia's own message is turned off for that.
- The Guide shows which controller you are using with the same ring, instead of a number.
- PlayStation and Switch controllers are told of as well when they are connected, disconnected or low on battery.
- Seven rows fill the Guide exactly, without half an empty one below them, and the buttons under the power menu and other
  questions are part of their window.
- A long message at the bottom gets a second line and stays longer. Before, its end was cut off.

## 0.8.7

- **Games from Epic Games, GOG and the EA app** are in My Games by themselves, with covers and genres where Steam's store
  has them. Show me has a choice for each. A game that you had added yourself stays the way it is.
- **Search in My Games, My Apps and My Pins.** Press Start or Ctrl+F, or click the box above the menus.
- Under a row of covers is now what there is to know about the selected game: what kind it is, who made it, when you last
  played it, and how many achievements you have.
- An empty My Games starts on Add a game, and goes to the games once some are found.
- **Your Steam and SteamGridDB keys are encrypted** by Windows for your account, and kept in one place for all profiles.
  They were plain text in the settings of each profile before; RX360 takes them out of there by itself.
- White writing can be read on every background: the buttons at the bottom, the names of the other tabs, and the small
  writing in the Guide.
- Settings, pins and profiles are saved without holding up the picture, and a power cut while saving no longer leaves a
  damaged file.
- Artwork takes less work to load. The moving patterns are only made ready when a theme uses them.

## 0.8.6

- **Everyone has their own Steam account.** Settings > Profile > Steam account links one to your profile or unlinks it,
  and the friends, achievements, name and picture you see are those of that account. The first profile keeps the account
  that Steam is signed in to. All others start without one, so link yours once.
- A new profile asks for all it needs on one page, and makes the Xbox 360 profile with the same name by itself. A new
  name is your new gamertag too, without asking.
- **Thirteen new themes**, glossy ones of the late 2000s and some with flowers: Metro Aero, Frutiger Aero, Aero Glass,
  Aqua, Dewdrops, City Lights, Daybreak, Fresh Leaves, Wildflowers, Peony Garden, Lavender Fields, Sunflower and
  Rainforest. What they are made of can be chosen by itself too: glossy tiles, ten backgrounds, and the patterns
  bubbles, soft lights, light ribbons, hills and clouds, flowers and leaves.
- Personalise, and anything else on the dashboard, can be opened from the Guide while something is starting. It was
  behind the launch screen before, which did not react to any button but B and could stay for minutes.
- An Xbox 360 game started from the Guide over another program brings the dashboard along if it has something to ask.
- Closing a game asks in a small window like the power menu, with the name of the game on the button.
- "Stopped early" no longer appears for an Xbox 360 game that you closed yourself.
- Signing out ends an Xbox 360 game that is running, after a warning about unsaved progress. It then goes to Home, which
  has the first look of RX360 and nothing of whoever was there.
- The names and optimised settings of Xbox 360 games are also fetched when Download artwork is off.
- If the profiles cannot be copied before an update, a new gamertag or adding a profile from a file, nothing is changed.
- A report no longer has the numbers of Xbox 360 profiles in it.
- A damaged file with a profile can no longer use up the memory of the PC.

## 0.8.5

- **Xbox 360 games.** Add a folder with your own games under Add a game > Xbox 360 games, and they are in My Games with
  their names and covers. Press A to play. The first time, RX360 gets Xenia, a free program by other people, and makes
  you an Xbox 360 profile; after that a game starts at once.
- Everyone who has a profile in RX360 has one in Xbox 360 games to match, with saved games of their own. If you change
  your name, RX360 asks whether your gamertag should follow.
- The settings that A1eNaz's list has for a game are used from the start. Settings > Xbox 360 has choices for all
  games, and X > Xbox 360 Settings has them for one: quality, sharpening, V-Sync, DirectX 12 or Vulkan, frame rate.
- If a game stops right after it started, RX360 offers to try safer settings.
- RX360 looks for a newer Xenia once a day, copies your profiles before it puts it in, and can go back to the version
  before. You can also use a Xenia you have already.
- Achievements has those of Xbox 360 games beside those of Steam, with the gamerscore that the games gave you. They need
  no key.
- Settings > Profile can save your profile to a file, with your saved games of the Xbox 360, and add one from a file on
  another PC.
- RX360 writes down what it does and what goes wrong in `logs\rx360.log`. Settings > System has Open the log folder, and
  Make a report, which puts what helps to find a mistake into one file without your keys and names.

## 0.8.4

- Nothing changes in RX360 itself. A build that gets stuck now stops after 20 minutes, so it cannot hold up the
  releases after it.

## 0.8.2

- New animations for starting, signing in, putting the dashboard away and turning the launcher off. At the
  start, streaks of light circle in, and the name comes out of a flash.
- The Guide opens more slowly, fanning out its sections and bringing in the rows one after another.
- The Steam profile has the Steam logo.
- X in the Guide signs out of your profile, after asking. Signed out, the Guide has Sign In and Create Profile, and
  X signs in. Y in the Guide goes to Home.
- The Guide shows the number, from 1 to 8, of the controller you are using.
- The first time RX360 starts, it asks who is signing in: your Steam profile, a default one, or a new one.
- With more than one profile, RX360 now asks who is playing when it is started or opened again, instead of
  opening as whoever used it last. Settings > Profile > Auto Sign-In signs one profile in without asking. It
  replaces Ask who is playing.

## 0.8.1

- RX360 can update itself. When the dashboard is opened it looks for a newer version, and Update now downloads
  it, checks it, installs it and opens RX360 again. Settings > System has Check for updates, and a switch to stop
  checking on its own.
- Settings > System > Uninstall RX360 opens Windows' list of installed apps.
- A Steam game's achievements are shown in RX360, with their pictures, descriptions, how many players have
  them and when you unlocked them.
- Achievements in the Guide, under Profile: all your Steam games, with how far along you are in each.
- Hold the Guide button, or Back + Start, for one second for the power menu: turn off the controller, or let the PC
  sleep, restart, shut down or sign out. It is also in the Guide under Settings > Power.
- Exit Dashboard, in the power menu, puts the dashboard away while the Guide button goes on working.
- The Guide now opens when the button is let go rather than when it is pressed, to tell a press from a hold.
- A mistake in `games.json` or `apps.json` is now said, with its line, instead of your games just disappearing.
- A damaged settings or profiles file is kept under another name and you are told, instead of being written over.
- RX360 now has a licence: MIT.

## 0.7.1

- The Guide is light or dark like the apps in Windows, and changes along with them. To always have one of the two,
  use Settings > Personalise > Colours of the Guide. This replaces Dark Guide, and themes no longer change it.
- Questions and open menus no longer show through the Guide.
- The dashboard opens sooner. On the test PC it took 0.27 instead of 0.40 seconds, and 0.31 instead of 0.69 while
  the PC was busy, as it is just after signing in. The graphics card, shaders and fonts are now got ready side by
  side, and looking for apps and updates waits until the dashboard is there.
- `start-up.txt` in the data folder tells how long Windows waited before it started RX360, and how long RX360 took.

## 0.7.0

**After you launch something**

- A launch screen with the game's picture takes over while it loads. B leaves it.
- Games and apps that are open are marked Running. Choosing one again goes back to it and does not start it twice.
- Close a game, app or website from the Guide or its details. If it does not close, for example because it asks
  whether to save, RX360 says so and lets you go to it, leave it, or end it.
- The dashboard comes back when a game closes.

**For everyone who uses the PC**

- Several profiles, each with its own pins, history, theme, name and picture.
- Six languages: English, Spanish, French, German, Italian and Brazilian Portuguese. You can add your own.
- Text size, high contrast, and less or no motion.
- A 12-hour or 24-hour clock, with the date.
- Choose the screen the dashboard opens on. The window's size and place are remembered.
- Remove one thing from the recent ones, or clear them all, without hiding anything.

**Making it yours**

- 22 themes, 26 backgrounds, 24 tile colours and any colour of your own, patterns, corners, gaps, see-through
  tiles, ways to show what is selected, a dark Guide, and button names for Xbox, PlayStation or Nintendo.
- Save your own theme as a file, and share it.
- New sounds: Android, Ubuntu and KDE, and the Steam Deck's and Windows' own if they are on your PC. Folders of
  sounds in `sounds` now show up as styles of their own.

**Installing**

- An installer, `RX360.msi`, which Windows can change, repair and uninstall under Installed apps. It asks for no
  administrator rights and runs no programs.
- RX360 now stops when Windows shuts down or an installer has to replace it, even if it waits in the background.

## 0.6.2

- No more hidden commands, made-up key presses or silent installs, after Microsoft Defender stopped 0.6.1.

## Earlier

See the [history](https://github.com/Sunaez/RX360/commits/main).
