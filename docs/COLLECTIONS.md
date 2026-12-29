# What a collection looks like

Credenza makes a collection for each console, show, artist, album, comic series and playlist, and one for all
movies. It takes their covers from what is in them. Files in the folder of a collection can say it better, and
what you enter in Credenza counts over both:

1. what you change in the menu of the collection, under *Details*
2. the files described here
3. for consoles, what comes with Credenza: a cover, a background, the year, the maker and a description
4. what the games, videos, tracks and comics in it say

Credenza only reads these files. *As found* in *Details* goes back from 1 to what is below it. After changing a file, scan the
library again in *Settings › Library*, or start Credenza anew.

## The files

```
ROMs/snes/
├── info.xml
├── cover.png
├── fanart.jpg
└── Super Metroid.sfc
```

`info.xml` has any of these:

```xml
<?xml version="1.0" encoding="UTF-8"?>
<info>
  <title>Super Nintendo</title>
  <description>Sixteen bits, and two more buttons on the shoulders.</description>
  <year>1990</year>
  <publisher>Nintendo</publisher>
</info>
```

`year` and `publisher` are only for consoles.

| Image | Names, the first that is there |
|---|---|
| Cover | `poster`, `cover`, `folder`, `thumb` |
| Background | `fanart`, `backdrop`, `background` |

They are `.jpg`, `.jpeg` or `.png`. Each file is optional: a cover alone is enough, and
what it does not say comes from below.

## Where they go

| Collection | Folder |
|---|---|
| Console | the one named after it, such as `ROMs/snes` |
| All movies | `Movies` or `Films`. With another name it has to be a folder of your library or directly in one, have only movies and an `info.xml` |
| Show | that of the show, above its seasons |
| Artist | the one with only that artist, such as `Music/Queen` |
| Album | the one with its tracks, or with its `CD1`, `CD2` |
| Comic series | the one with its comics, if they are all of that series |
| Playlist | beside it, by its name: `Evening.xml`, `Evening.jpg` and `Evening-fanart.jpg` for `Evening.m3u` |

- An artist is always called what the tracks say, so `title` does nothing there.
- A console with another title keeps its own name in the settings for emulators and buttons.
- A show can also have a `tvshow.nfo`, as Kodi writes it, with a genre, a rating and a studio. `info.xml` counts first.
- Collections that you make in Credenza have no folder. Set them up in *Details*.
