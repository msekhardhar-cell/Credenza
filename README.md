<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./assets/logo/lockup-dark.svg">
  <img src="./assets/logo/lockup-light.svg" alt="Credenza" height="96">
</picture>

# Credenza

Games, video, music and comics on your TV, with a gamepad. For Linux, written in Rust.

English · [Tiếng Việt](./README_vi.md)

Credenza builds a library from your folders and opens each item in the right player: games in
[RetroArch](https://www.retroarch.com) and other emulators, videos in [mpv](https://mpv.io), music and comics in players of its own.

**Status:** early development, no release yet.

## Features

- **Library:** covers and descriptions from your files, or from the web if you allow it; collections, favorites, and going on where you stopped.
- **Games:** retro consoles, PlayStation 2 and 3, PSP, Dreamcast, Xbox, and Linux games for the PC. The emulators are downloaded and set up for you; you add the BIOS files that some need.
- **Themes:** one for each type of content, ready to use, adjustable, and [written in Slint](./docs/THEMES.md) if you want your own.
- **Full screen or decorated:** a game with its cover and gamepad around it, music with lyrics and a record that turns.
- **Overlay:** the *Guide* button opens your music and a browser over whatever plays.
- **Captures:** [pictures and videos](./docs/CAPTURES.md) of the screen, from the gamepad.
- **Tools:** a [file explorer](./docs/FILE_EXPLORER.md), a browser, and a [command line](./docs/COMMAND_LINE.md) for scripts.

## Installation

For 64-bit computers (x86-64). There are two ways:

| | For | What you get |
|---|---|---|
| **Flatpak** | a computer with a Linux desktop | an app like any other |
| **Image** | a computer only for the TV | a whole system that starts into Credenza |

Until the first [release](https://github.com/zen8labs/Credenza/releases), you build the file yourself:

```sh
git clone https://github.com/zen8labs/Credenza.git
cd Credenza
```

At its first start, Credenza downloads the emulators and a browser, about 700 MB.

### Flatpak

Needs `git`, `make` and `flatpak`.

```sh
make flatpak
flatpak install --user target/flatpak/credenza-*.flatpak
flatpak run io.github.magiskboy.Credenza
```

### Image

Needs `git`, `make`, `podman`, Rust by [rustup](https://rustup.rs), and a drive of 16 GB or more. NVIDIA cards have no driver in it yet.

```sh
make image    # target/image/credenza-<version>-x86_64.img.xz
```

Write that file to the drive with [balenaEtcher](https://etcher.balena.io), and start the computer from it.
**This erases the whole drive.** [`docs/IMAGE.md`](./docs/IMAGE.md) has every step.

## Development

```sh
make retroarch    # once, for games
make run          # build Credenza and open it in a window
make              # list all commands
```

[`DEVELOPMENT.md`](./DEVELOPMENT.md) says what has to be installed and how it all works. Contributors, human or agent, follow [`AGENT.md`](./AGENT.md).

## License

[GPL-3.0-only](./LICENSE). What comes with Credenza has licenses of its own; some libretro cores may not be used commercially.
