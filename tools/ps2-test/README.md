# PS2 test

A small program for Windows that tries whether PS2 games can be as seamless in RX360 as Xbox 360 games are. It is not a part of RX360 and is never released
with it. The plan is in [docs/plans/ps2-ps3.md](../../docs/plans/ps2-ps3.md).

It gets PCSX2 2.6.3 from GitHub, asks for the BIOS of your own PS2 and for one game, starts the game with the settings RX360 would write, and writes down
every window that shows up. After about 45 seconds it puts a window in front, as the Guide would be. Back and Start together, or F10, closes the game.
Everything is in a folder *PS2 test* beside the program, with `report.txt` for what happened. A PCSX2 that is installed is not changed.

```bash
cargo test
cargo build --release --target x86_64-pc-windows-gnu
```
