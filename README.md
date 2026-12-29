<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./assets/logo/lockup-dark.svg">
  <img src="./assets/logo/lockup-light.svg" alt="Credenza" height="96">
</picture>

# Credenza

A frontend for games, video, music and comics on a TV, written in Rust and made for a gamepad. It
manages what you have on your disks, shows it, and hands it to the right player.

**Status:** early development; there is no release yet.

## How it works

Credenza has two parts:

- **The frontend** builds a library from your folders, and is what you see and browse. It
  leaves playing all of that to the players.
- **The players** are programs of their own, which Credenza starts, follows and comes back from. One that
  crashes does not take Credenza with it.

| Content | Player |
|---|---|
| Games | [RetroArch](https://www.retroarch.com), in a build that comes with Credenza and that Credenza sets up |
| Video | [mpv](https://mpv.io), with controls in the look of Credenza |
| Music | `music-player`, part of this project; goes on in the background while you browse or read |
| Comics (CBZ) | `comic-reader`, part of this project |

## Features

- **A library that builds itself** from folders, file names and the metadata beside the files.
  Covers and descriptions can also be looked up online, which is off until you turn it on.
- **Emulators without setting up.** When Credenza starts for the first time, it downloads Flycast,
  PCSX2, PPSSPP, RPCS3 and xemu from their makers, and Sony's
  firmware for PlayStation 3: about 450 MB, in the background. The original BIOS files that some consoles need are yours to add: put them in a folder
  with your games, and Credenza finds them.
- **Games for the PC beside those for consoles.** Add any Linux program in *Settings › Games › PC games*. It gets
  a cover and a place in your collections, and is shown like the others: all over the screen, or in a part of it with a picture around.
  A game that only knows X11 has a window of the desktop instead.
- **Themes, ready to use.** Twelve come with Credenza, three for each type of content. Games, video, music
  and comics each have a theme of their own. Home and Settings always look the same, and the tabs are
  of glass that takes on the colors behind it.
- **Themes you can change while Credenza runs.** They are written in [Slint](https://slint.dev) and loaded
  at runtime: save a file, and Credenza shows it. Nothing has to be built. See
  [`docs/THEMES.md`](./docs/THEMES.md).
- **Themes you can adjust.** The maker of a theme says which colors, sizes and layouts can be changed,
  and everybody can change those in Settings.
- **Going on where you were** in a video or a comic.
- **Settings for each type**, collection or single item, such as the shader of one game.
- **Collections of anything.** Pick games, films, albums and comics by hand, or keep a filter such as
  comedies of the nineties. One collection can be in another, and each is shown where you want it.
- **Your own metadata**, covers and favorites, over what was found. Consoles, films, shows and albums can bring a
  name, a description and images in files of their own: see [`docs/COLLECTIONS.md`](./docs/COLLECTIONS.md).
- **Your files, from the sofa.** Copy a game from a USB stick into the library, rename or delete it, with
  a gamepad. See [`docs/FILE_EXPLORER.md`](./docs/FILE_EXPLORER.md).
- **A browser of its own**, for the web and its videos, in *Settings › Utilities*. It is Chromium in the build of
  ungoogled-chromium, is downloaded at the first start (210 MB, 800 MB on the disk) and stays up to date. It takes a mouse and a keyboard.
- **Full screen or decorated.** Decorated, a game leaves room for its cover, the time and the gamepad of its console,
  on which the buttons light up that you press; one for a handheld is shown on that handheld. A video has its colors around it and the next
  episodes, music a record that turns and the lyrics, and a comic the others of its series. Change it while it plays, in the overlay, or for a whole
  type, a collection or one item: *Display* in *Settings* and in the menus.
- **An overlay over whatever plays**, with the browser and your music: the Guide button, or Shift+Tab once
  it is on in *Settings › Interface*. A game or video waits meanwhile.
- **Pictures and videos of the screen** from the gamepad, of anything that plays. See
  [`docs/CAPTURES.md`](./docs/CAPTURES.md).
- **For scripts, too.** Commands change settings, open a tab or play a file, and wait until that is
  over. See [`docs/COMMAND_LINE.md`](./docs/COMMAND_LINE.md).
- **Gamepad, keyboard or mouse.** Everything but the browser works with a gamepad alone.

## Platforms

Linux amd64. It will be released as a Flatpak, for [Bazzite](https://bazzite.gg) with GNOME, and as an image of a whole
machine that starts into Credenza: see [`docs/IMAGE.md`](./docs/IMAGE.md). Windows amd64 is paused, and macOS is not supported.

## Getting started


```sh
cargo build                  # Credenza, the music-player, the comic-reader, the file-explorer and the hub-compositor
vendor/retroarch/build.sh    # RetroArch with its cores and shaders, for games
cargo run -p hub-desktop     # add "-- --windowed" for a window
```

Videos need `mpv` in `PATH`. Credenza looks in the usual folders for music, videos, ROMs and comics;
choose others in Settings.

## Contributing

This project is built almost entirely by coding agents. All source, comments,
logs, and commit messages are in **English**, and all contributors (human or
agent) follow [`AGENT.md`](./AGENT.md).

## License

[GPL-3.0-only](./LICENSE). What comes with Credenza has licenses of its own; some of the libretro cores may
not be used commercially.
