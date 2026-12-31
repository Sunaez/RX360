# Plan: more consoles, modded Minecraft and split screen

What someone sees and presses, for each system. How it is built is in [more-systems-build.md](more-systems-build.md).
Written 31 December 2026. **None of this is built yet.** The pictures are mock-ups, drawn by RX360's own screens with the
planned words, made-up games and a few real modpacks.

## The idea

**There is nothing to set up. There are only games.** Nobody chooses an emulator, opens a wizard or visits Settings first.
They press A on a game. If something is missing, RX360 asks for that one thing, and then the game starts by itself.

| | Questions the first time | What only the user can do | Presses after that |
|---|---|---|---|
| Xbox 360, as it is now | 1 | Nothing | 1 |
| PS2 | 1, or 2 if no BIOS is found | Give the BIOS of their own PS2 | 1 |
| PS3 | 2 | Download one file from Sony | 1 |
| Minecraft, already in the Modrinth App | 1 | Nothing | 1 |
| Minecraft, from nothing | 2 | Install the app, sign in to Microsoft | 1 |
| Switch | 1 | Have a working emulator already | 1 |
| Split screen | 1 | Install Nucleus Co-op | X, Split Screen, then A for each player |

## Rules for every system

1. **Ask late.** Only when a game is started, and only for what that game needs.
2. **Look before asking.** An emulator, a BIOS or a file that is on the PC already is used, not asked for.
3. **One question at a time, at most three answers.** The first is chosen already and is right for most people. The last is
   always *Not now*, which changes nothing.
4. **Ask while it downloads.** The next question comes at once, not after the wait.
5. **The game that waits starts by itself.** If the user went on to something else, a message says it is ready instead.
6. **No window of an emulator, ever.** Where a window of others cannot be avoided, say so before it opens, and only once.
7. **The same words and places for all.** Whoever knows how Xenia works here knows all of them.
8. **Name the game and the console, not the machinery.** No "firmware", "instance", "serial", "backend" or "handler". "BIOS"
   stays, as people have to look for it by that name.
9. **Every message says what to do next**, and that saved games are safe when someone could doubt it.

## What they all share

### Adding games

*Add a game* gets two rows: **Console games**, in the place of *Xbox 360 games*, and **Minecraft modpacks**.

![Add a game](img/add-a-game.jpg)

*Console games* does not ask which console. It shows folders with games it has found on this PC. Choose one with A and RX360
sees which console each file is for. Today this opens the folder window of Windows, which needs a mouse; that stays as the
last row. The search looks at the folders of emulators that are installed and at folders with telling names, not at
everything on the PC.

![Folders with games](img/folders.jpg)

Afterwards, one message: "14 PS2 games and 3 PS3 games found". They are in My Games between all the others, with a filter for
each console.

### Waiting

The launch screen as it is now, with one line that tells the truth. B goes back, and the download goes on.

![Waiting](img/ps2-wait.jpg)

| When | Line |
|---|---|
| Getting an emulator | Getting PCSX2, 40%. The game starts by itself. |
| Setting it up | Getting PCSX2 ready |
| A slow first start | Getting the game ready. This takes a while, but only the first time. |
| Otherwise | Starting |

Xenia would show its download here too, in place of only a message.

### When something goes wrong

The same for all systems, with the question Xenia has now.

| What happened | What is said | Answers |
|---|---|---|
| No internet | "PCSX2 was not downloaded: no connection" | A on the game tries again |
| Wrong file chosen | "That is not a PS2 BIOS. Nothing was changed." | The same question again |
| The game stops early | "{Game} stopped early", with the reason if it is known | Try safer settings / Try again / Leave it |
| The game's file is gone | "{Game} is not where it was. Is its drive connected?" | |
| A game known not to work | "{Game} does not work with RPCS3 yet" | Try it anyway / Leave it |
| Something else is running | "{Game} is still open" | Close it / Go to it / Leave it open |
| A new version is worse | *Go back to the version before*, in Settings | |

### More than one person

Whoever is signed in to RX360 plays with saved games of their own, on every console. This is made silently at the first
start. It is never a question.

### Settings

One page, *Console games*, takes the place of *Xbox 360 games*. The value on each row says at a glance what is ready. A on a
row that needs something asks the same question as the game would.

![Settings for console games](img/consoles.jpg)

Each console opens a page with the same rows in the same order, and rows it has no use for are left out: *Quality*,
*Sharpening*, *V-Sync*, *Look for a newer ...*, *Update automatically*, *Go back to the version before*, *Use my own ...*.
Under X, one game has the same rows with "As all games" to begin with, *Safer settings*, *Notes about this game* and *Forget
my choices*. Anything an emulator can do beyond that is left out on purpose.

## PS2

**First time**

1. A on a PS2 game.

   ![Get PCSX2?](img/ps2-get.jpg)

2. While it downloads, RX360 looks for a BIOS: in the folder of a PCSX2 that is installed, beside the games, and in Downloads.
   It knows one by what is in it, not by its name. **If it finds one, there is no second question.** If not:

   ![One file from your PS2](img/ps2-bios.jpg)

3. The game starts, full screen, with the controller working.

**If PCSX2 is there already**, step 1 is "Use the PCSX2 on this PC?" with *Use it*, *Get a new one* and *Not now*. *Use it*
brings its BIOS along. Its saved games are copied for the person who is signed in, and the old ones stay where they are.

**Kept simple:** no choice of BIOS or region, as RX360 takes the one that fits the game. No memory cards to make or name.
PCSX2's fixes for single games are on by themselves. Pictures look sharper than on the console from the start, by as much as
the PC can carry.

**The honest limit:** *How to get it from my PS2* opens PCSX2's own guide. It takes a real PS2 and some patience. RX360 cannot
shorten that, and must never point to a download.

## PS3

**First time**

1. A on a PS3 game: "Get RPCS3?", in the words of the PS2.
2. While it downloads:

   ![One file from Sony](img/ps3-fw.jpg)

3. *Open Sony's page* opens the browser. The user downloads the file, and that is all: RX360 watches Downloads for this one
   file, checks it, installs it without a window, and starts the game. Nobody has to find a file or come back and press
   anything. *I have the file* is for those who keep it elsewhere.
4. The first start of each game is slow, and the launch screen says so. It stays as long as RPCS3 is working.

   ![First start](img/ps3-first.jpg)

**If RPCS3 is there already**, RX360 offers to use it as for the PS2, and step 2 is not needed when it has its file.

**Kept simple:** names and pictures come from the game itself, so nothing is searched for. Settings that are known to work for a
game are fetched and used without a word. *Notes about this game* says in one line how well it runs: "Plays from start to
finish", "Starts, but has problems", or "Does not work yet". Only the last one asks before starting.

**The honest limit:** the PS3 is hard on a PC. On a weak one, "Runs slowly on many PCs" belongs in the notes, not in a
question.

## Minecraft

**If the Modrinth App is there**, there is no onboarding. Its modpacks are in My Games the next time RX360 starts, with name,
picture and last played. A starts one. The first time, one question, as Minecraft for Java cannot be played with a controller:

![Play with your controller?](img/mc-pad.jpg)

It is only asked when a controller is in use, the modpack has no mod for it, and Controlify has a version that fits. The two
mods that Controlify itself needs come with it, unless they are there. The answer counts for this modpack; after a second *Add it*, RX360 does it for
all without asking.

**From nothing**

1. *Add a game*, *Minecraft modpacks*. The list opens at once, before anything has to be installed.

   ![Minecraft modpacks](img/modpacks.jpg)

2. A on a modpack shows what it is, with pictures and *Get It*.
3. Without the app:

   ![Get the Modrinth App?](img/mc-app.jpg)

   RX360 notices when the app is installed and signed in, and goes on with the modpack that was chosen.
4. The app gets the modpack. RX360 sees it arrive, says "Cobblemon is ready", and it is in My Games.

**Kept simple:** the list shows only modpacks Controlify has a version for, so whatever is chosen can be played from the couch.
That leaves plenty: by a rough count, 79 of the 100 most downloaded. *Show me* has *All modpacks* for the rest. No choice of
loader, Java, memory or version; the app picks them.

**The honest limits:** installing the app and signing in to Microsoft need a mouse and keyboard, once. Minecraft has to be
bought. **To test:** how many presses the app asks for when RX360 hands it a
modpack, and whether RX360 can tell that someone has signed in.

## Switch

**First time**

![Choose your Switch program](img/sw-ask.jpg)

Choose it once, and all Switch games start with A from then on. If the program has several users, one more question asks which
one belongs to the person who is signed in.

**Kept simple:** two rows in Settings: *Use my own program* and *User*. How games look stays in that program.

**The honest limit:** this is less than the others get, and on purpose. RX360 does not download a Switch emulator, name one,
link to one or say anything about keys. Nintendo has had many of them taken off GitHub, and RX360 lives there too. One notice
could take away RX360 and its updates for everybody.

## Split screen

**Under X**, a game that can do it has one more row. Games that cannot, do not show it.

![Split Screen under X](img/split-row.jpg)

**First time**

![Split screen needs Nucleus Co-op](img/split-get.jpg)

RX360 opens the page instead of installing it, as virus scanners complain about Nucleus and that must be the user's own
decision. It notices when Nucleus is there and goes on.

**Every time**

![Who is playing](img/split-join.jpg)

1. Each player presses A on their own controller and gets a card with their name and picture.
2. X changes the layout: *Side by side* or *One above the other* for two. With three or four there is only one.
3. Y starts. Everyone is in their place, and the next time the same players are in already.
4. *Close Game* in the Guide closes it for all, and puts the game back as it was.

**Kept simple:** no handlers to look for, no controllers to drag, no screens to arrange. Games with anti-cheat never show the
row, as it could get someone banned.

**The honest limit: this cannot be built on today's Nucleus.** From outside it can only be told to *select* a game. A person
then has to drag controllers and press Play with a mouse. It needs a small change in Nucleus itself, which its makers have to
accept. So:

- **Show nothing until that works.** The last version of this plan had a half step that opened Nucleus and left the user
  there. It breaks rules 6 and 7, so it is gone.
- **What works without Nucleus comes first:** PS2, PS3 and Xbox 360 games with split screen of their own. RX360 gives every
  controller that is on to the console, and the players only press Start.

## Order

| | What | Why here |
|---|---|---|
| 1 | Shared parts, tried out on Xenia: folders that are found, the line while waiting, the page *Console games* | Better for people today, and everything else stands on it |
| 2 | Minecraft that is in the Modrinth App already | Least work, no onboarding but one question |
| 3 | PS2 | Closest to Xenia |
| 4 | PS3 | The same, with Sony's file and slow first starts |
| 5 | Finding new modpacks | Needs the test of the app's own questions |
| 6 | Switch | Small, once the shared parts are there |
| 7 | Split screen | Waits for Nucleus. Ask its makers now, as the answer takes time |

Each is ready when someone who has never used an emulator gets from *Add a game* to playing with nothing but the screen to
help them, and when it has been tried on a real Windows PC with a controller only.

## To decide

1. **Switch:** as above, or leave it out? As above is my advice.
2. **Split screen:** if Nucleus' makers say no, look after a changed copy of it, or drop it? I would drop it.
3. **Minecraft:** this is for the Modrinth App. Is that where your modpacks are?
