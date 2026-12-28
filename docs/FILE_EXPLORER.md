# file-explorer

Shows what is on the disks, and copies, moves, renames and deletes it, with a gamepad alone. Credenza
opens it from **Settings › Utilities › Files**, and it works without Credenza too:

```
file-explorer [options] [folder]
```

It begins with the places there are: the home folder, the folders of the library if Credenza opened it,
the drives below `/run/media`, `/media` and `/mnt`, and the whole system. A drive that is connected
meanwhile shows up by itself. Within the Flatpak there is no whole system, as that would be the one in
the sandbox.

## Controls

| | Gamepad | Keyboard | Mouse |
|---|---|---|---|
| Move | Directions | Arrow keys | Click, wheel |
| Open | A | Enter, Space | Click what has focus |
| To the folder above, and out in the end | B | Esc | Right click |
| Menu | Select | M | The button at the top |
| A screen up or down | Shoulder buttons | Page Up, Page Down | |
| First or last | | Home, End | |

These are the buttons of an Xbox gamepad; what is in the same place counts on others.

Everything else is in the menu. **Copy** and **Move** take what has focus, and in the folder where it is
to go the menu then begins with a row that puts it there. **Select** is for several: A selects then, the
menu is about all that is selected, and B ends it.

A name is written with the keys on the screen, or on a keyboard if no gamepad is connected. A file keeps
its extension. As in Credenza, X deletes a letter and Start is the same as **Done**.

## What happens to files

- Nothing is overwritten. Where there is something with the same name, you are asked: keep both,
  replace, or skip. What is replaced goes to the trash.
- A copy has the name `.file-explorer-….part` until it is complete and on the disk. If it is stopped,
  also by Credenza, or fails, it is deleted. Only if the program is killed, you log out meanwhile, the
  power fails, or the disk does not answer for three seconds does it stay, and can be deleted.
- What is moved to another disk is deleted where it was once all of it is copied.
- **Move to trash** uses the trash of the system. Where there is none, such as on some network drives,
  you are asked whether to delete it forever.
- A link is copied as a link. Deleting one leaves alone what it leads to.
- A folder is not merged with one of the same name.

A file in the library that gets another name or place is a new one for Credenza: how far it was played
and whether it is a favorite stay with the old one.

## Opening files

A file is opened with the application that the system has for it, by `gio open`. That application knows
nothing of the settings of Credenza, and does not say how far it came. While it has the screen, the
explorer leaves the gamepad to it. One that knows no gamepad needs a keyboard or a mouse to be left. In the Flatpak the system may ask which application to use, which needs
one too.

Credenza is back once the explorer is closed. Outside of the Flatpak it also waits for the applications
that were opened. Pressing Select and Start twice ends the explorer (ADR-0080), what it is copying, and
outside of the Flatpak those applications too.

## Options

| Option | Values | |
|---|---|---|
| `--place` | a folder | One more to begin at. Can be given several times |
| `--stdio` | | Hear from Credenza over the standard input when to end, see [`PIPE.md`](./PIPE.md) |
| `--windowed` | | In a window |
| `--gamepad-mapping` | an SDL mapping | Where the buttons of a gamepad are. Can be given several times |

The order of files and whether hidden ones are shown are kept in `settings.json` in
`~/.local/share/file-explorer`.

## Trying it without a person

`FILE_EXPLORER_NAV` has what to press, separated by commas: `up`, `down`, `left`, `right`, `page-up`,
`page-down`, `first`, `last`, `confirm`, `back`, `menu`, `erase` and `done`. `wait:500` waits for so many milliseconds,
`key:Left` presses a key, `click:X:Y` clicks, `wheel:N` turns the wheel up, and `shot:FILE` writes the
screen to a file, as raw RGBA with its size in `FILE.dims`. `FILE_EXPLORER_SNAPSHOT` is a file for the
screen at the end, and `FILE_EXPLORER_SIZE` the size of the window with `--windowed`, such as
`1920x1080`. With either of the first two, gamepads are not read.
