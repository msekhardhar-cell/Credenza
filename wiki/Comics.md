Credenza has a comic reader of its own, for CBZ files with JPEG, PNG or WebP pages.

![The comic reader](images/comic.webp)

- [Controls](#controls)
- [Settings](#settings)
- [Manga and webtoons](#manga-and-webtoons)
- [Using it without Credenza](#using-it-without-credenza)

## Controls

| | Gamepad | Keyboard | Mouse |
|---|---|---|---|
| Turn the page | Left, Right | ← → | Click near the left or right edge |
| Scroll | Up, Down | ↑ ↓ | Wheel, touchpad |
| Read on: scroll, then turn | A | Enter, Space | |
| Ten pages back or ahead | LB, RB | Page Up, Page Down | Page bar in the menu |
| First, last page | | Home, End | |
| Zoom out, in | LT, RT | `-`, `+` | |
| Menu | Select | M | Click in the middle |
| Leave | B | Esc | Right click |

Left and Right follow the reading direction: from right to left, Left goes on.

The reader continues where you stopped. At the end it offers the next comic of the folder. A finished comic starts over the next time.

## Settings

**Settings › Comics** counts for all comics. The menu of a series or a comic has the same settings under **Reader**, which count before those.

| | |
|---|---|
| Direction | Left to right, right to left, or long strip |
| Two pages | Side by side on a wide screen |
| Cover by itself | So that double pages line up as in the book |
| Fit | Whole page, or width of the screen |
| Split wide pages | Show a scanned double page as two pages |
| Crop borders | Cut off empty margins |
| Background | Black, gray or white |
| Display | [Full screen or decorated](Decorated-Mode-and-Overlay) |

Changes in the menu of the reader are kept for all comics, except where Credenza or the comic has a setting of its own. Then they last until you close it.

## Manga and webtoons

- **Manga** opens from right to left by itself if its `ComicInfo.xml` has `<Manga>YesAndRightToLeft</Manga>`. Otherwise, set **Direction** in the menu of the series.
- **Webtoons** read best with **Long strip**.

## Using it without Credenza

A build from source also gives you the reader as a program of its own:

```
comic-reader [options] <file.cbz>
```

| Option | Values |
|---|---|
| `--direction` | `ltr`, `rtl`, `strip` |
| `--default-direction` | The same, for comics that do not say theirs |
| `--two-pages`, `--cover-alone`, `--split-wide`, `--crop` | `yes`, `no` |
| `--fit` | `screen`, `width` |
| `--background` | `black`, `gray`, `white` |
| `--page` | Page to begin with, counted from 1 |
| `--windowed`, `--decorated` | |

It keeps settings and positions in `~/.local/share/comic-reader/`, and never writes to your comics.
