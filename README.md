<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./assets/logo/lockup-dark.svg">
  <img src="./assets/logo/lockup-light.svg" alt="Credenza" height="88">
</picture>

**An open source couch frontend for games, movies, music and comics on Linux**

[![CI](https://github.com/zen8labs/Credenza/actions/workflows/ci.yml/badge.svg)](https://github.com/zen8labs/Credenza/actions/workflows/ci.yml)
[![License: GPL v3](https://img.shields.io/badge/license-GPLv3-blue.svg)](./LICENSE)
![Platform: Linux x86-64](https://img.shields.io/badge/platform-Linux%20x86--64-lightgrey.svg)

[Demo video](https://youtu.be/51VVQfnSZNw) · [Installation](#installation) · [Documentation](#documentation) · [Report a bug](https://github.com/zen8labs/Credenza/issues) · [Tiếng Việt](./README_vi.md)

<img src="./docs/images/library.webp" alt="The video library in Credenza">

</div>

Credenza turns a Linux PC into a console for everything you own. It scans your folders into one library that you browse with a gamepad, and launches each item in a dedicated player: RetroArch and standalone emulators, mpv, and its own music player and comic reader.

If you use EmulationStation for games and Kodi for the rest, Credenza is one interface for both.

## Features

- **38 consoles, preconfigured.** Ships its own RetroArch with 28 cores. Flycast, PCSX2, PPSSPP, RPCS3 and xemu are downloaded and configured on first launch.
- **PC games.** Add any Linux executable next to your ROMs.
- **Reads the metadata you have.** Kodi `.nfo`, EmulationStation `gamelist.xml`, `ComicInfo.xml`, audio tags and `.lrc` lyrics. Optional scraping from TMDB, TVmaze, MusicBrainz, RAWG, Comic Vine and libretro.
- **Themes.** 12 built in. Written in [Slint](https://slint.dev), with live reload.
- **Decorated mode.** Bezels that light up as you press buttons, ambient light around videos, a spinning record with synced lyrics.
- **In-game overlay.** Music controls and a web browser over anything that is running.
- **Capture.** Screenshots and H.264 recording from the gamepad, no OBS needed.
- **Scriptable.** A [command line](./docs/COMMAND_LINE.md) to launch, query and configure everything.

<table>
  <tr>
    <td><img src="./docs/images/consoles.webp" alt="Consoles on the home screen"></td>
    <td><img src="./docs/images/game.webp" alt="A Game Boy Advance game in decorated mode"></td>
  </tr>
  <tr>
    <td><img src="./docs/images/music.webp" alt="The music player with synced lyrics"></td>
    <td><img src="./docs/images/comic.webp" alt="The comic reader"></td>
  </tr>
</table>

## Installation

> [!NOTE]
> Credenza is in early development. There are no stable [releases](https://github.com/zen8labs/Credenza/releases) yet, only a canary build of the latest `main`.

### Canary

For a PC with a Linux desktop. Requires `flatpak`.

```sh
curl -LO https://github.com/zen8labs/Credenza/releases/download/canary/credenza-canary-x86_64.flatpak
flatpak install --user --or-update credenza-canary-x86_64.flatpak
flatpak run io.github.magiskboy.Credenza
```

### From source

```sh
git clone https://github.com/zen8labs/Credenza.git && cd Credenza
```

#### Flatpak

For a PC with a Linux desktop. Requires `flatpak` and `make`.

```sh
make flatpak
flatpak install --user target/flatpak/credenza-*.flatpak
flatpak run io.github.magiskboy.Credenza
```

#### Bootable image

For a dedicated TV box: a minimal system made of Fedora packages that boots straight into Credenza, with atomic updates and rollback. Requires `podman`, `make` and [rustup](https://rustup.rs) to build; a UEFI machine with Intel or AMD graphics and a 16 GB drive to run.

```sh
make image    # target/image/credenza-<version>-x86_64.img.xz
```

Flash it with [balenaEtcher](https://etcher.balena.io) or Rufus. **This erases the target drive.** See the [image guide](./docs/IMAGE.md).

### BIOS files

Some systems need a BIOS dumped from your own console. Drop it anywhere in your ROM folder and Credenza will find it. No games or BIOS files are included.

## Documentation

| | |
|---|---|
| [Bootable image](./docs/IMAGE.md) | Flashing, first boot, updates, recovery |
| [Collections](./docs/COLLECTIONS.md) | Metadata and artwork for consoles, shows and albums |
| [Themes](./docs/THEMES.md) | Customizing and writing themes |
| [Command line](./docs/COMMAND_LINE.md) | Scripting, launching from Steam |
| [Video](./docs/VIDEO.md) · [Music](./docs/MUSIC_PLAYER.md) · [Comics](./docs/COMIC_READER.md) | Controls and options of each player |
| [Captures](./docs/CAPTURES.md) · [Files](./docs/FILE_EXPLORER.md) | Screenshots, recordings, file management |

## Building from source

```sh
make retroarch    # once, about 300 MB of downloads
make run          # build and run in a window
make check        # lint and test
```

Dependencies and architecture are described in [DEVELOPMENT.md](./DEVELOPMENT.md); `make` lists all targets.

## Contributing

Bug reports and pull requests are welcome. Read [AGENT.md](./AGENT.md) first: it holds the design rules and conventions, for humans and coding agents alike.

## License

[GPL-3.0-only](./LICENSE). Bundled components keep their own licenses, and some libretro cores prohibit commercial use.

<sub>Screenshots show free content: open movies by the Blender Foundation (CC BY), Apotris by akouzoukos (GPL-3.0), "Cherry" by Josh Woodward (CC BY 4.0) and Pepper&Carrot by David Revoy (CC BY 4.0). Console names are trademarks of their owners, who are not affiliated with this project.</sub>
