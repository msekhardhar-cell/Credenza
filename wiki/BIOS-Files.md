Some consoles do not run games without their BIOS. Credenza includes no copyrighted BIOS files: you have to dump them from your own console.

- [Adding a BIOS](#adding-a-bios)
- [What is needed](#what-is-needed)
- [Files that are downloaded for you](#files-that-are-downloaded-for-you)
- [Placing files by hand](#placing-files-by-hand)

## Adding a BIOS

1. Put the file anywhere in your folder for games. The name does not matter: most files are recognized by their checksum.
2. Open **Settings › Games › Emulators**, then **RetroArch**, or the emulator that plays the console.
3. Choose **Update**. It shows *BIOS missing* as long as a file is missing for a console you have games for.

If you start a game whose BIOS is missing, Credenza asks as well. **Choose a folder** takes the files from any folder.

Credenza copies what it needs, and leaves your file where it is.

## What is needed

| Console | File | Needed |
|---|---|---|
| ColecoVision | `colecovision.rom` | Yes |
| Intellivision | `exec.bin` and `grom.bin` | Yes, both |
| Famicom Disk System | `disksys.rom` | Yes |
| Sega CD | `bios_CD_U.bin` (USA), `bios_CD_E.bin` (Europe), `bios_CD_J.bin` (Japan) | Yes, for the region of the game |
| Saturn | `mpr-17933.bin` (USA, Europe), `sega_101.bin` (Japan) | Yes, for the region of the game |
| PC Engine CD | `syscard3.pce` | Yes |
| Neo Geo | `neogeo.zip` | Yes |
| 3DO | `panafz1.bin`, `panafz10.bin` or `goldstar.bin` | Yes, one of them |
| Xbox | `mcpx_1.0.bin` and `bios.bin` | Yes, both |
| PlayStation 2 | Any | Recommended, see [below](#files-that-are-downloaded-for-you) |
| PlayStation 3 | System software | Downloaded |
| PlayStation | `scph5501.bin` (USA), `scph5502.bin` (Europe), `scph5500.bin` (Japan), and others | No, but some games run better |
| Dreamcast | `dc_boot.bin` | No, but some games run better |

All other consoles need nothing.

The region of a game is read from its file name, such as `(USA)` or `(Japan)`.

`neogeo.zip` and most versions of the Xbox `bios.bin` can only be recognized by name, so do not rename them.

## Files that are downloaded for you

The makers of these allow anyone to download them, so Credenza does it on the first start:

- **PlayStation 2:** [OpenPS2BIOS](https://github.com/TamaribaEmu/OpenPS2BIOS), a free replacement. It does not run every game. As soon as you add an original BIOS, that one is used.
- **PlayStation 3:** the system software, from Sony's own server.
- **Xbox:** an empty hard disk image, by the developers of xemu.

## Placing files by hand

You can also copy files to `games/bios/` in the [data folder](Installation#where-credenza-keeps-its-data), with exactly these names:

| Console | Path in `games/bios/` |
|---|---|
| Most | The file name in the table above |
| Neo Geo | `fbneo/neogeo.zip` |
| PlayStation 2 | `pcsx2/bios/`, any name |
| Dreamcast | `dc/dc_boot.bin` |
| Xbox | `xbox/mcpx_1.0.bin`, `xbox/bios.bin` and `xbox/xbox_hdd.qcow2` |
