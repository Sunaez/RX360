# Plan: PS2 and PS3 games

PS2 and PS3 games in My Games, started with one press of A, as Xbox 360 games are now. Written 1 January 2027. How it is built is in
[ps2-ps3-build.md](ps2-ps3-build.md). **Both are built**, except for what is marked *Later*. The pictures are mock-ups with made-up games.

## In short

- **There is nothing to set up. There are only games.** People press A on a game. If something is missing, RX360 asks for that one
  thing, and then the game starts by itself.
- **PS2 games are played with [PCSX2](https://github.com/PCSX2/pcsx2), PS3 games with [RPCS3](https://github.com/RPCS3/rpcs3).** RX360
  gets them, sets them up, updates and closes them. Nobody sees their windows.
- **Any game, not a chosen few.** RX360 looks at the files themselves to see which console a game is for, and finds names, covers and
  good settings in lists that other people keep for thousands of games.
- **The same choices as for Xbox 360 games:** frame rate, quality, sharpening, V-Sync and more, for all games or for one. PS2 games also have
  their 60 fps codes.
- **Only one thing for each console has to come from the user:** the BIOS of their own PS2, and one file from Sony for the PS3.

| | Questions the first time | What only the user can do | Presses after that |
|---|---|---|---|
| Xbox 360, as it is now | 1 | Nothing | 1 |
| PS2 | 1, or 2 if no BIOS is found | Give the BIOS of their own PS2 | 1 |
| PS3 | 2 | Get one file from Sony | 1 |

## What it takes today, and with RX360

| Today, with the emulators alone | With RX360 |
|---|---|
| Find the right website, download, unpack | *Get PCSX2* |
| Click through a wizard with a mouse | Nothing |
| Say where the games are, for each emulator | Once for all consoles. RX360 suggests the folders |
| Set up every controller | Nothing |
| Look for covers | Nothing |
| Read a wiki for the settings of a game | Nothing |
| Update by hand | Nothing, and one press goes back |
| Leave full screen and find the window to close it | The Guide |

## Adding games

*Add a game* gets one new row, **Console games**, in the place of *Xbox 360 games*.

![Add a game](img/add-a-game.jpg)

It does not ask which console. It shows folders with games it has found on this PC, and how many are in each. A puts a folder in or
takes it out. Today this opens the folder window of Windows, which needs a mouse; that stays as the last row.

![Folders with games](img/folders.jpg)

Afterwards, one message: "14 PS2 games and 3 PS3 games found". They are in My Games between all the others.

![My Games](img/library.jpg)

- **The console is in the corner of the cover**, bottom right. Games from Steam have Steam's mark there.
- ***Show me*** has one choice for each console that has games.
- **New files show up by themselves**, as Xbox 360 games do now.

![Only PS2 games](img/library-ps2.jpg)

### What is found for a game

I checked these lists today:

| | PS2 | PS3 |
|---|---|---|
| **Name** | 12,645 discs in a list that comes with PCSX2 | In the game itself |
| **Cover** | 10,215 of 12,838 discs, free and without a key | 20 of 24 discs I tried at random, free and without a key |
| **Picture behind it** | From SteamGridDB, if there is a key | In many games themselves |
| **Good settings** | Built into PCSX2, used by itself | A list for 2,302 games |
| **60 fps codes** | 482 games | 283 games, most only with the game's update |
| **How well it runs** | Notes for about 3,000 discs | A list of 6,811 games |

If no cover is found, the tile shows the name, as for any other game, and Y looks for one.

### Which files work

| | PS2 | PS3 |
|---|---|---|
| Work | ISO, CHD, CSO, BIN and others that PCSX2 opens | Folders with a game, and ISO files that are not locked |
| Later | | Games from the PlayStation Store, as they also need licence files |
| Do not work | | ISO files that are still locked, without their key |

![This game is still locked](img/ps3-locked.jpg)

## The first PS2 game

1. **A on the game.**

   ![Get PCSX2?](img/ps2-get.jpg)

2. **RX360 downloads it, 27 MB, and looks for a BIOS meanwhile:** in the folder of a PCSX2 that is installed, beside the games, and in
   Downloads. It knows one by what is in it, not by its name. **If it finds one, there is no second question.** If not:

   ![One file from your PS2](img/ps2-bios.jpg)

   *Choose the file* lists files that could be one. If somebody is still copying theirs, RX360 notices when it lands in Downloads.

3. **The launch screen says what is going on, and the game starts.** Full screen, with the controller working.

   ![Waiting](img/ps2-wait.jpg)

**If PCSX2 is there already**, step 1 is:

![Use the PCSX2 on this PC?](img/ps2-mine.jpg)

**What is done without a word:** the BIOS that fits the game's region, a memory card for each person, sharper pictures than on the
console, and up to four controllers. Two players need nothing. For three or four, RX360 plugs in what the PS2 needed an
extra box for.

**The honest limit:** *How to get it from my PS2* opens PCSX2's own guide. It takes a real PS2 and some patience. RX360 cannot shorten
that, and must never point to a download.

## The first PS3 game

1. **A on the game:** "Get RPCS3?", in the words of the PS2. 37 MB.
2. **While it downloads:**

   ![One file from Sony](img/ps3-fw.jpg)

   *Open Sony's page* opens the browser. The user downloads the file, and that is all. RX360 watches Downloads for this one file,
   checks it, installs it without a window, and starts the game. Nobody has to come back and press anything.
3. **The first start of each game is slow.** RPCS3 has to turn the game into something a PC understands. That can take many minutes, so the
   launch screen says so and stays. After that the game starts quickly.

   ![First start](img/ps3-first.jpg)

**Get it over with** (*Later*). When PS3 games were added, RX360 offers once to do the slow part for all of them, in the evening for example. It is
also under Settings.

![Get PS3 games ready](img/ps3-ready.jpg)

It starts each game, waits until there is a picture, and closes it. So it also finds out which ones do not start at all. Games that
are known not to work are left out.

**The honest limit:** the PS3 is hard on a PC. Of the 3,010 discs on RPCS3's list, 2,131 can be played to the end and 822 start but
have problems. And "playable" there means on a good PC. X > *PS3 Settings* says it in one line, under *Notes about this game*.

Only a game that does not get as far as playing asks first: "{Game} does not work with RPCS3 yet", *Try it anyway* or *Leave it*.

## Playing

The same for all consoles, and the same as now:

- **The Guide opens over the game**, with Return to Game and Close. Both emulators have a setting to stop the game while another window
  is in front, so **the game should wait while the Guide is open**. Xbox 360 games do not do that today.
- **Everyone has their own saved games**, made silently for whoever is signed in. It is never a question.
- **Several players:** every controller that is on belongs to the game, in the order of the Guide's numbers.
- **Closing** asks the game to close, without a question from the emulator in between.

## When something goes wrong

![Stopped early](img/stopped.jpg)

| What happened | What is said | Answers |
|---|---|---|
| No internet | "PCSX2 was not downloaded: no connection" | A on the game tries again |
| Wrong file chosen | "That is not a PS2 BIOS. Nothing was changed." | The same question again |
| Sony's file is not complete | "The file from Sony is not complete. Download it once more." | Open Sony's page / Not now |
| The game stops early | "{Game} stopped early", with the reason if it is known | Try safer settings / Try again / Leave it |
| The game's file is gone | "{Game} is not where it was. Is its drive connected?" | |
| Another console game is open | "{Game} is still open" | Close it / Go to it / Leave it open |
| A new version is worse | *Go back to the version before*, in Settings | |
| Windows lacks a part | The question Xenia has now | |

## Settings

One page, *Console games*, takes the place of *Xbox 360 games*. Each row says at a glance what is ready. A on a row that needs
something asks the same question as the game would, so everything can also be done beforehand.

![Settings for console games](img/consoles.jpg)

### The same choices as with Xenia

Each console has a page with the choices for all its games, and each game has its own under X. Left and right change a value, as they do for Xbox
360 games now. A choice for one game comes before the one for all, and *Forget my choices* takes it back.

| | Xbox 360 now | PS2 | PS3 |
|---|---|---|---|
| **Optimised settings** | A1eNaz's list | What PCSX2 knows about the game | RPCS3's list |
| **Frame rate** | For some games | The 60 fps codes | The codes for a higher frame rate |
| **Widescreen** | | On or off | The PS3 has it already |
| **Quality** | Automatic, Performance, High, Highest | The same | The same |
| **Sharpening** | Automatic, Off, Sharpen, Upscale | The same | The same |
| **V-Sync** | Automatic, On, Off | The same | The same |
| **Graphics** | Automatic, DirectX 12, Vulkan | The same, and DirectX 11 | Vulkan, or OpenGL for old cards |
| **Codes** | | All codes for this game, one by one | The same |
| **Safer settings** | For one game | The same | The same |
| **Notes about this game** | A1eNaz's page | PCSX2's wiki | How well it runs, and RPCS3's wiki |
| **Updates, going back, my own** | Yes | The same | The same |

![PS2 settings for all games](img/ps2-settings.jpg)

![Settings of one PS2 game](img/ps2-game.jpg)

**For everything else**, *Use my own PCSX2* plays with one that the user has set up, with every setting it has. RX360 then changes nothing in it.
That is how it is with Xenia now.

### 60 fps on the PS2

**Yes, and nobody has to look for codes.** PCSX2 comes with them: for 766 discs, which are 482 games. I counted them in the version RX360 would
get. Among them are *GTA San Andreas*, *Vice City*, *Kingdom Hearts II*, *Silent Hill 2*, *Black* and *Need for Speed Underground 2*. In some, such as *Burnout 3*, it is only for the menus. Many other PS2 games already run at
60 fps, and need none.

- **For all games:** *Frame rate* > *60 fps if possible*. Games without a code are played as they are.
- **For one game:** *Frame rate*. If there is no code it says "None known".
- **The speed is set as well.** Most of these codes need a faster PS2 than the real one, and say by how much. Used alone, they make the game
  stutter. RX360 reads the number and sets it.
- **Off at first**, as with Xenia, because a few games show mistakes with them and a slow PC gets slower.
- **European discs** ran at 50 pictures a second on the console. Their code often brings 50, not 60. RX360 shows the number that is true.

***Codes* has all the others**, such as no blur or skipped cutscenes:

![Codes](img/ps2-codes.jpg)

*Add codes from a file* takes codes that somebody else made for PCSX2 (`.pnach`). RX360 checks that they are for this game.

### A higher frame rate on the PS3

RPCS3 keeps a list as well: codes for a higher frame rate for 283 games, such as *Demon's Souls* and *Red Dead Redemption*. It works the same way, but there are two limits:

- **Most need the game's last update.** Of 702 discs and downloads with such a code, only 96 can use it as they came. For the others, RX360 says
  "Needs the update of this game", and not that there is no code. Whether it can also get that update from Sony is to be found out.
- **It takes a fast PC**, as the PS3 is hard work already at 30.

![Settings of one PS3 game](img/ps3-game.jpg)

## Rules

1. **Ask late.** Only when a game is started, and only for what that game needs.
2. **Look before asking.** What is on the PC already is used, not asked for.
3. **One question at a time, at most three answers.** The first is right for most people. The last is always *Not now*.
4. **Ask while it downloads.** The next question comes at once, not after the wait.
5. **The game that waits starts by itself.** If the user went on to something else, a message says it is ready.
6. **No window of an emulator, ever.**
7. **Name the game and the console, not the machinery.** No "firmware", "serial", "shader" or "backend". "BIOS" stays, as people have
   to look for it by that name.
8. **Every message says what to do next**, and that saved games are safe when someone could doubt it.

A code changes how a game runs. Those for more lives or money are in RPCS3's list too. They are only under *Codes*, and always off at first.

RX360 has no games, no BIOS and no file of Sony's in it, does not fetch games or a BIOS from anybody, and does not say where to find
them. The README says so.

## Order

Each step is a release that is useful by itself.

| | What | Done when |
|---|---|---|
| 1 | **Proof.** PCSX2 started by a small test program with the settings RX360 would write | On your PC: a 60 fps code works, no window, no question, the controller works, the Guide opens over it, it closes cleanly |
| 2 | **Shared parts**, tried out on Xenia: folders that are found, the line while waiting, the page *Console games* | Xbox 360 games work exactly as before, and are easier to add |
| 3 | **PS2** | Somebody who never used an emulator gets from *Add a game* to playing with a controller only |
| 4 | **PS3**, with the same small test first | The same |
| 5 | **Get PS3 games ready**, marks in the corner of covers | Five games in one evening, without anybody there |

Later, if wanted: achievements for PS2 games with an account at RetroAchievements, trophies for PS3 games, and going on where you stopped.

**PS2 first**, as it is closer to Xenia and runs well on far more PCs.

## Decided

- **Sony's file** comes from Sony's page, in the browser.
- **PS2 first**, which can be tested.
- **Frame rate** is a choice, and off at first.
- **The test program** for step 1 is ready: [tools/ps2-test](../../tools/ps2-test).
