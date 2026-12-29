# music-player

Plays music files through GStreamer, with something on the screen that moves with them. Credenza
starts it when a track is opened, and it works without Credenza too:

```
music-player [options] [file or folder...]
```

It takes files, folders with everything in them, and playlists (`.m3u`, `.m3u8`). Without any, it goes on with what was playing last. Only one runs at a
time: started again, it hands what it was given to the one that is there.

## Controls

| | Gamepad | Keyboard | Mouse |
|---|---|---|---|
| Go through the track, on the bar | Left, Right | ← → | Click on the bar |
| Go to the buttons, and back to the bar | Down, Up | ↓ ↑ | |
| Do what the button does; on the bar, play or pause | A | Enter | Click |
| Play or pause, whatever is open | Start | Space | Click beside the buttons |
| Open the menu, or close it | Select | M | Its button |
| Louder, quieter | In the menu | In the menu | Wheel |
| Close what is open; else leave | B | Esc | Right click |

There are no other keys. At the end of the bar is the time that is left. Under it are the buttons for the track before, for playing and for the next track,
and at the right those for what moves with the music (each press goes to the next one), for the favorite (when Credenza is
running), the queue and the menu.

**Left and Right go ten seconds back or ahead.** Held, the bar goes on by itself, faster and faster: from 10
seconds of the track per second on, and twice as fast after each second, up to 30 seconds, or a fifteenth of a long
track. The music goes there when the button is let go, and nothing moves any more. It is the same over
[videos](./VIDEO.md).

In the queue, A plays a track. To the right of it are three buttons, which move it up, move it down and take it out.
Going to the previous track more than three seconds into one starts that one again.

The controls go away after four seconds without any being used. These are the buttons of an Xbox
gamepad; what is in the same place counts on others.

Leaving ends the player, unless it was started with `--background` and there is something to
play: then its window goes away and the music goes on. This needs D-Bus, and so Linux. The one that Credenza
started goes on, too.

## What moves with the music

All are in the colors of the cover, and can be changed at any time while listening: with the button that has three
bars on it, or in the menu. The name of the new one is shown for a moment.

| Name | |
|---|---|
| `bars` | The spectrum, from the bottom up |
| `ring` | The spectrum around a round cover |
| `wave` | The wave, as on an oscilloscope |
| `flow` | Colors that flow into each other |
| `warp` | The wave, with each picture made of the one before, after MilkDrop |
| `analyzer` | Columns of lights with peaks that fall, after Winamp |
| `mirror` | The spectrum up and down, on both sides of the cover |
| `tunnel` | What was heard, coming along the walls of a tunnel |
| `stars` | Stars that fly by, faster with the beat |
| `fire` | Flames as high as the spectrum |
| `ridges` | What was heard, as lines one behind the other |
| `spectrogram` | What was heard in the last eight seconds, by time and tone |

`warp`, `ridges` and `spectrogram` need the whole window, so the cover is not shown with them.
With the others it can be hidden. That is kept, as is what moves.

**Change visual** in the menu goes to another one by itself, with each track or after one, three or five minutes of
music. They come in random order, each once before one comes again. A visual that is chosen by hand stays for its
time and is the one that is kept. With the visual `off` nothing changes.

## Lyrics

A track that has lyrics shows them in place of the cover, over what moves with the music, which is darker
then. They come from the first of these that is there:

1. a file with the name of the track that ends in `.lrc`, beside it
2. the lyrics in the tags of the track

With times, as `[01:23.45]` before a line, the line that is sung is in the middle and the brightest. Without
any, they pass by evenly for as long as the track is. A file can be in UTF-8 or UTF-16, have several times
before one line, and an `[offset:]`. Times of single words are left out, and so are the times that MP3 files can
have in their tags (`SYLT`). **Lyrics** in the menu hides them, and that is kept.

## Equalizer

**Equalizer** in the menu has eight choices: Bass, Treble, Vocal, Rock, Pop, Jazz, Classical and Electronic. Each
makes some parts of the sound quieter and none louder, so that loud music is not distorted. The volume makes up
for that. The choice is kept, and is the same for all music.

## Sleep timer

**Sleep timer** in the menu stops the music after 15, 30 or 60 minutes, or at the end of the track. The row shows how
many minutes are left. The music gets quieter during the last 20 seconds and is then paused; the volume is as
before when it goes on. The time runs on during a pause. It is not kept for the next time.

## Options

| Option | Values | |
|---|---|---|
| `--replay-gain` | `off`, `track`, `album` | Which loudness that the files name is evened out |
| `--gapless` | `yes`, `no` | Whether tracks follow each other without a gap |
| `--visual` | a name from [the list](#what-moves-with-the-music), or `off` | What moves with the music |
| `--start` | a number | The track to begin with, counted from 1 |
| `--shuffle` | `yes`, `no` | In random order |
| `--device` | a name | What to play on, also by what PipeWire calls it. If it is not there, the usual device is used |
| `--background` | | Go on playing when the window is left |
| `--decorated` | | The record, with what is playing and its lyrics beside it. The list takes the place of the record |
| `--windowed` | | In a window |
| `--stdio` | | See [Credenza](#credenza) |
| `--gamepad-mapping` | an SDL mapping | Where the buttons of a gamepad are. Can be given several times |

`--devices` lists the names for `--device`, and opens no window.

For ReplayGain, gapless and the visual, the first of these that says something counts:

1. a change made in the menu since the queue was opened
2. the track itself, if Credenza says so (not for the visual)
3. the option, or what Credenza says for all music
4. what was set in the menu before
5. by album, without gaps, bars

A change in the menu is kept, unless an option had something to say about that setting. Then it
is only until another queue is opened. The device is never kept.

## Credenza

With `--stdio` the player speaks to Credenza over its standard input and output, and waits for what it is to play.
[`PIPE.md`](./PIPE.md) has what they say. The music goes on when the window is left, also without D-Bus. If
Credenza is gone, the player ends, unless its window is there.

`music-player devices` says what can be played on in the same way, and nothing else.

## D-Bus

On Linux the player is `org.mpris.MediaPlayer2.music_player`, with the interfaces of
[MPRIS](https://specifications.freedesktop.org/mpris-spec/latest/), so the desktop's own media
controls and media keys work. There is one player at a time: a second start hands over what it was to play, with
the method `Open` of `Credenza.MusicPlayer` at the same path. One that Credenza starts ends the player that is
there.

## Files

In the data folder of the platform, `~/.local/share/music-player` on Linux: `settings.json`,
the queue in `queue.json`, where it was in `playing.json`, and where long recordings were left in
`positions.json`. Music files are never written to.

## What can be played

What GStreamer has plugins for. The player looks for the same files as Credenza in folders: MP3, FLAC,
Ogg, Opus, M4A, AAC, WAV, AIFF, APE and WavPack. A file that cannot be played is skipped.

- MP3 files written by FFmpeg (`Lavc` in their tag) keep a gap of about 37 ms, also with
  `--gapless yes`. FLAC has none.
- There is no crossfade yet.
- Tracks can be moved and taken out of the queue in the window. They are added in Credenza.

## Trying it without a person

| Variable | |
|---|---|
| `MUSIC_PLAYER_NAV` | What to press, such as `right,down,confirm`; also `back`, `toggle`, `key:Left`, `down:Left` and `up:Left` to hold it, `click:X:Y`, `wheel:-1` and `wait:500` |
| `MUSIC_PLAYER_SNAPSHOT` | A file to write the screen to at the end: raw RGBA, with the size in a file beside it. Needs `SLINT_BACKEND=winit-software`, which has no visuals |
| `MUSIC_PLAYER_SIZE` | The size of the window with `--windowed`, such as `1920x1080` |
| `MUSIC_PLAYER_MINUTE` | How many milliseconds a minute takes for the sleep timer and for visuals that change |
| `MUSIC_PLAYER_SINK` | A GStreamer element to play to in place of the device, such as `fakesink sync=true`, to hear nothing |
