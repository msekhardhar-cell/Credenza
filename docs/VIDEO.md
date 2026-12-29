# Videos in mpv

Credenza plays videos in [mpv](https://mpv.io) (ADR-0039). It has to be installed, as `mpv` in
`PATH`; the Flatpak of it is not found. Credenza was tried with mpv 0.41.

Opening an episode plays it and then the ones after it in its show. A movie is played alone. Credenza
is back when the last one ends, or when mpv is left. Music that was playing pauses meanwhile.

## Full screen or decorated

*Display* in *Settings › Video*, and in the menu of a show or a video, says whether a video has the whole screen or a part of it, with
its colors around it, what it is, how much is left and the next episodes (ADR-0090). The overlay changes that while it plays: mpv is
started once more then, and goes on at the same place with the same audio and subtitles. A decorated video is shown without HDR.

## Controls

Credenza brings a script, `hub.lua`, that draws the controls in mpv (ADR-0040). They take the place of
those of mpv. The names of the buttons are those of an Xbox gamepad; what counts is where a button
is.

| Button | Key | |
|---|---|---|
| A | Enter | Pause and go on; choose what has the focus |
| Start | Space | Pause and go on |
| B | Esc | Close what is open; else back to Credenza |
| Select | M | Open the settings, or close them; the controls, if the video has nothing to set. A gamepad does it when the button is let go, as [Select with X or Y](./CAPTURES.md) is for captures |
| Left and right | the same | 10 seconds back or on. Held: go through the video with a picture of the place, faster and faster, and go on there when let go |
| Up and down | the same | Show the controls, and move between the bar and the buttons under it |

Left, right, up and down are the D-pad or the left stick. Under the bar, at the right, there is an icon each for
the settings (a gear), the chapters (a list) and the episodes (a stack), if the video has something for it. No other
button of a gamepad does anything: subtitles and audio are in the settings.

Held, left and right begin to go on after 0.4 seconds: at 10 seconds of the video per second, and twice as fast after
each second, up to all of the video in 15 seconds, or 30 seconds per second for a short one. When the button is let go,
nothing moves any more. It is the same in the [music-player](./MUSIC_PLAYER.md#controls).

Moving the mouse shows the controls too. A click on the bar goes there, and one on the video pauses.

While paused, the controls stay until B closes them. The next episode is announced
15 seconds before the end of one: A plays it at once, and B sends that away.

Buttons that were assigned in Credenza count in mpv too. mpv reads one gamepad only. A D-pad that calls itself a stick,
as on many clones, is a D-pad for mpv (ADR-0063). What `input.conf`
has for a button or key wins over the script, except in what is open. All other keys do what they
always do in mpv; M, which mutes there, is the menu here, as in all of Credenza (ADR-0077). Another interface for mpv, such as uosc, would be shown as well: leave it out of the
`scripts` folder.

### The overlay

Guide, or Shift+Tab once it is on in *Settings › Interface*, opens Credenza's overlay (ADR-0084). The video pauses until
it is closed, unless it was paused before.

### Settings while watching

They are for the video that plays, and only for this time: the next episode, and the same one opened
again, are as set in Credenza (ADR-0052).

| Row | There if | |
|---|---|---|
| Video | there are two video tracks | A shows the tracks |
| Audio | there are two audio tracks | the same |
| Subtitles | there are any | the same, and `Off` |
| Subtitle size | subtitles are on | Left and right: 50 % to 200 % |
| Subtitle delay | subtitles are on | Left and right: 0.1 seconds, up to 5 either way |

Left and right go on while held, and A does the same as right. B goes back from the tracks to the
settings. They close by themselves after 10 seconds, but not while paused.

## Going on where a video was left

mpv keeps the position itself, among its `watch_later` files: on leaving, and every minute while
it plays, so that little is lost if it is killed. From 90 % on, a video counts as watched and
begins anew the next time. "Remember position" turns all of that off.

Credenza keeps a copy of how far a video was watched, for its details, its cover and the shelf
**Continue** on the home tab. The shelf has the movies that were begun, and one episode of each show:
the one watched last or, when that is finished, the next one that is not. A show opens at that
episode too. Less than a minute does not count.

The menu of a video has *Play from the start*, and marks it as watched or not watched. mpv is then
told to begin at 0, whatever it remembers.

## Settings

They are made for all videos on Settings → Video, and for a show, all movies or one video in its
menu (Select on it) under Player. The closest one counts. What is not set is up to mpv: what
it remembers for that very file, and then `mpv.conf`, which Credenza never writes to. What is set in
Credenza wins over both. mpv is told not to remember tracks, or the size and delay of subtitles: to keep
those, set them in Credenza.

| Setting | For | In mpv |
|---|---|---|
| Audio language, Subtitle language | everything | `--alang`, `--slang` |
| Subtitles | everything | `--sid=auto` with `--subs-fallback=yes`, or `--sid=no` |
| Subtitle size | everything | `--sub-scale` |
| Aspect ratio | everything | `--video-aspect-override` |
| Fill the screen | everything | `--panscan` |
| Deinterlacing | everything | `--deinterlace` |
| Remember position (on if not set) | everything | `--save-position-on-quit`, `--resume-playback` |
| Hardware decoding | all videos | `--hwdec=auto`, or `no` |
| Audio passthrough | all videos | `--audio-spdif`, for AC-3, E-AC-3, DTS, DTS-HD and TrueHD |
| Video track, Audio track, Subtitle track | one video | `--vid`, `--aid`, `--sid` |
| Audio delay, Subtitle delay | one video | `--audio-delay`, `--sub-delay` |

Whatever else mpv can do is set in `mpv.conf`.

## Limits

- **On Windows** Credenza does not know how far a video was watched, so there is nothing on the shelf.
  mpv goes on where it was left all the same.
- When Credenza ends while mpv plays, it follows that again once it is started. What was watched while
  Credenza was not there and is over by then is only known to mpv.
- When Credenza is started again while mpv plays, its window can cover that of mpv.
- The pictures in the controls are made while you look, so on a slow disk they take a moment. A video
  they cannot be made of has none.
- mpv cannot be stopped with a gamepad alone if it hangs. With a keyboard or a mouse, Credenza's window
  behind it can stop it.
