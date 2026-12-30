Credenza has a music player of its own. It shows synced lyrics or visuals on the TV, and keeps playing while you browse.

![The music player with synced lyrics](images/music.webp)

- [Controls](#controls)
- [Playing while you browse](#playing-while-you-browse)
- [Queue](#queue)
- [Visuals](#visuals)
- [Lyrics](#lyrics)
- [Equalizer and sleep timer](#equalizer-and-sleep-timer)
- [Settings](#settings)
- [Using it without Credenza](#using-it-without-credenza)
- [Limits](#limits)

## Controls

| | Gamepad | Keyboard | Mouse |
|---|---|---|---|
| Seek: 10 seconds, or hold | Left, Right | ← → | Click the bar |
| Move between the bar and the buttons | Down, Up | ↓ ↑ | |
| Press the focused button; on the bar, play or pause | A | Enter | Click |
| Play or pause | Start | Space | Click beside the buttons |
| Menu | Select | M | Menu button |
| Volume | In the menu | In the menu | Wheel |
| Close what is open, or leave | B | Esc | Right click |

The controls hide after four seconds. The keys for media on your keyboard and the media controls of your desktop work too.

## Playing while you browse

Leaving the player does not stop the music. A mini-player appears at the top of Credenza. Music pauses when a game or a video starts, and the [overlay](Decorated-Mode-and-Overlay#overlay) can start it again.

## Queue

Opening a track plays its album or playlist from there. In the menu of a track, album, artist or playlist, **Play next** and **Add to queue** add it to what is playing.

The queue button in the player lists what comes next. Each track has buttons to move it up, move it down and remove it.

## Visuals

![The bars visual behind the lyrics](images/music-visual.webp)

There are twelve, all in the colors of the cover. The button with three bars switches to the next one.

| Name | |
|---|---|
| `bars` | The spectrum |
| `ring` | The spectrum around a round cover |
| `wave` | An oscilloscope |
| `flow` | Colors flowing into each other |
| `warp` | A feedback effect in the style of MilkDrop |
| `analyzer` | Columns with falling peaks, in the style of Winamp |
| `mirror` | The spectrum on both sides of the cover |
| `tunnel` | A tunnel made of the sound |
| `stars` | A starfield that follows the beat |
| `fire` | Flames as high as the spectrum |
| `ridges` | Lines behind each other |
| `spectrogram` | The last eight seconds by time and pitch |

**Change visual** in the menu picks another one with each track, or every one, three or five minutes.

## Lyrics

Lyrics are shown in place of the cover. They come from:

1. an `.lrc` file with the same name as the track, next to it
2. the lyrics in the tags of the track

With timestamps, the current line is highlighted. Without, the text scrolls evenly over the length of the track. Word-by-word timing and `SYLT` tags are not supported, and lyrics are never downloaded. **Lyrics** in the menu hides them.

## Equalizer and sleep timer

- **Equalizer** has the presets Bass, Treble, Vocal, Rock, Pop, Jazz, Classical and Electronic. They only lower parts of the sound, so nothing is distorted; turn up the volume to make up for it.
- **Sleep timer** pauses the music after 15, 30 or 60 minutes, or at the end of the track. The last 20 seconds fade out.

## Settings

**Settings › Music**, and the menu of an album or a track under **Player**:

| | |
|---|---|
| ReplayGain | Even out the loudness by track or by album, using the ReplayGain tags of your files |
| Gapless | Play tracks without a gap. On by default |
| Volume | Of a single track |
| Leave out of shuffle | For a single track |
| Remember position | Continue long recordings, such as audiobooks and mixes, where you stopped |
| Display | [Full screen or decorated](Decorated-Mode-and-Overlay) |

## Using it without Credenza

A build from source also gives you the player as a program of its own:

```
music-player [options] [file, folder or playlist...]
```

| Option | Values | |
|---|---|---|
| `--replay-gain` | `off`, `track`, `album` | |
| `--gapless` | `yes`, `no` | |
| `--visual` | A [name](#visuals), or `off` | |
| `--start` | A number | Track to begin with, counted from 1 |
| `--shuffle` | `yes`, `no` | |
| `--device` | A name from `--devices` | Sound output |
| `--background` | | Keep playing when the window is closed |
| `--decorated`, `--windowed` | | |

Without files, it continues with the last queue. Only one player runs at a time: files given to a second one are handed to the first.

It keeps its settings and queue in `~/.local/share/music-player/`, and never writes to your music.

## Limits

- There is no crossfade.
- MP3 files made with FFmpeg keep a gap of about 37 ms between tracks. FLAC has none.
