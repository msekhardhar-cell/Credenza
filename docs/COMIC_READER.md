# comic-reader

Reads comics in CBZ files (a ZIP archive of JPEG, PNG or WebP pages). Credenza starts it when a
comic is opened, and it works without Credenza too:

```
comic-reader [options] <file.cbz>
```

It fills the screen, goes on where the comic was left, and offers the next file of the folder
at the end. A comic that was read to its end begins anew.

## Controls

| | Gamepad | Keyboard | Mouse |
|---|---|---|---|
| Turn the page | Left, Right | ← → | Click near the left or right edge |
| Scroll, when a page is higher than the screen | Up, Down | ↑ ↓ | Wheel, touchpad |
| Read on: scroll, then turn | A | Enter, Space | |
| Ten pages back or ahead | Shoulder buttons | Page Up, Page Down | Page bar in the menu |
| First or last page | | Home, End | |
| Smaller, larger | Triggers | `-` `+` | |
| Menu | Select | M | Click in the middle |
| Leave | B | Esc | Right click |

Pressed once, a direction scrolls a fifth of the screen and a trigger zooms by a step. Held, both go
on evenly until let go, and scrolling gets faster.

Left and Right follow the direction of reading: in a comic that is read from right to left,
Left goes on. When a page is wider than the screen, they show the rest of it first.

These are the buttons of an Xbox gamepad; what is in the same place counts on others. The others do nothing.

At the end, the next comic is named as it calls itself in its `ComicInfo.xml`, or else by its file.

## Options

They count until the reader is closed, and outrank what is set in its menu.

| Option | Values | |
|---|---|---|
| `--direction` | `ltr`, `rtl`, `strip` | From left to right, from right to left, or one page below the other |
| `--default-direction` | the same | For comics that do not say theirs |
| `--two-pages` | `yes`, `no` | Two pages side by side. A screen that is higher than wide shows one |
| `--cover-alone` | `yes`, `no` | The first page by itself then, as in a book |
| `--fit` | `screen`, `width` | Whole pages, or as wide as the screen |
| `--split-wide` | `yes`, `no` | A page that is two pages is shown as those |
| `--crop` | `yes`, `no` | Cuts off empty borders |
| `--background` | `black`, `gray`, `white` | What is around the pages |
| `--page` | a number from 1 on | Where to begin, instead of where the comic was left |
| `--windowed` | | In a window |
| `--decorated` | | Smaller pages, with the comics before and after it in its folder beside them |
| `--gamepad-mapping` | an SDL mapping | Where the buttons of a gamepad are. Can be given several times |
| `--stdio` | | See below |

For each setting, the first of these that says something counts:

1. a change made in the menu since the reader was started
2. the option
3. for the direction: `ComicInfo.xml` in the comic, if it has `<Manga>YesAndRightToLeft</Manga>`
4. for the direction: `--default-direction`
5. what was set in the menu before
6. left to right, two pages, cover by itself, whole pages, black

A change in the menu is kept for all comics, unless 2, 3 or 4 had something to say about that
setting. Then it is only until the reader is closed.

## Speaking to Hub

With `--stdio`, the reader says over its standard output how far comics are read, whenever another page
shows. It ends when it is told to over its input. [`PIPE.md`](./PIPE.md) has the messages.

```
comic-reader positions
```

says the same about every comic that was read, and does nothing else. Those that were last read with an
older version are left out, as it did not remember when that was.

## Covers

```
comic-reader covers <list>
```

This opens no window. It makes images of front covers from the first page of comics, as JPEG
files of at most 1280 pixels on the longest side. Each line of the file `<list>` names a comic
and where its cover is to be:

```json
{"comic":"/comics/Akira 1.cbz","cover":"/covers/akira-1.jpg"}
```

A cover that is there already is left alone. Where the first page is wide, it is the whole
cover of the book, and only the front is taken: the right half, or the left one of a comic
that is read from right to left. Each file appears once it is complete.

## Files

Settings are in `settings.json` and positions in `positions.json`, in the data folder of the
platform: `~/.local/share/comic-reader` on Linux. Comics are never written to.

## Trying it without a person

| Variable | |
|---|---|
| `COMIC_READER_NAV` | What to press, such as `right,right,menu,down,confirm`; also `key:Right`, `click:X:Y`, `wheel:-1` and `wait:500` |
| `COMIC_READER_SNAPSHOT` | A file to write the screen to at the end: raw RGBA, with the size in a file beside it. Needs `SLINT_BACKEND=winit-software` |
| `COMIC_READER_SIZE` | The size of the window with `--windowed`, such as `1920x1080` |
