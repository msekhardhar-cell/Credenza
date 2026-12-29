# The command line

Credenza is started with `credenza`, and the same command sets and controls it: for scripts, for a
shortcut of the desktop, or for another launcher such as Steam. How it is built is in ADR-0069 of
[`DEVELOPMENT.md`](../DEVELOPMENT.md).

In the Flatpak it is `flatpak run io.github.magiskboy.Credenza`, and in this repository
`cargo run -p hub-desktop --`.

| | |
|---|---|
| `credenza` | Starts Credenza, or brings it to the front if it runs |
| `… open <tab>` | Shows a tab: `home`, `games`, `video`, `music`, `comics`, `captures`, `settings` |
| `… play <file>` | Plays something from the library |
| `… play <file> --wait` | The same, and ends when that is over |
| `… scan` | Looks for new content, and ends when that is done |
| `… status`, `status --json` | Says whether Credenza runs, which tab is open and what plays |
| `… overlay` | Opens the overlay over what is being played, or closes it |
| `… quit` | Ends Credenza; what is being played goes on, but ends too [without a desktop](./CONSOLE.md) |
| `… config …` | Settings, see below |
| `… theme …` | Making a theme, see [`THEMES.md`](./THEMES.md) |
| `--version`, `--help` | |

These come before the command:

| | |
|---|---|
| `--windowed`, `--fullscreen` | How Credenza starts this time, whatever is set |
| `--data-dir <dir>` | The Credenza that keeps its data in this folder, rather than the usual one or that of `CREDENZA_DATA_DIR` |

A command that worked returns 0. Otherwise it says why on the error output, and returns 1.

`open` and `play` start Credenza if it does not run. `play --wait` ends that Credenza again afterwards, so it can
be what Steam starts for a game. While something is played, Credenza does not come to the front, open a tab or
play something else.

## Settings

```sh
credenza config list                       # everything, and what it is set to
credenza config get time.zone
credenza config set time.zone Asia/Ho_Chi_Minh
credenza config set folders.games ~/ROMs /mnt/games
credenza config set games.playstation-2.scale 4
credenza config unset games.playstation-2.scale
credenza config export hub.json            # what is not as usual
credenza config import hub.json            # on another computer
credenza config set key.tmdb < key.txt     # or without "<", to type it
```

They count at once if Credenza runs. If a value is wrong, the message has those there are, and nothing is
changed; so it is with a file to import if anything in it is wrong. `-` in the list means that nothing is
set, and the player decides.

| Name | Values |
|---|---|
| `language` | `en` |
| `fullscreen`, `online` | `on`, `off` |
| `size` | `80`, `90`, `100`, `110` |
| `accent` | `#7da2ff`, `#5fd0c5`, `#4fd6a0`, `#f2b05e`, `#ff8a6b`, `#f183c0` |
| `time.format` | `24h`, `12h`, `off` |
| `time.date` | `on`, `off`: the date in the top bar |
| `time.date-format` | `iso`, `day-first`, `month-first` |
| `time.zone` | `system`, or a name such as `Europe/Paris` |
| `volume.sounds`, `volume.music` | 0 to 100: sounds of the interface, and background music |
| `output` | `system`, or the name of a device for sound, as in *Settings › Sound* |
| `sound.volume`, `sound.microphone-volume` | 0 to 100. The system keeps these four, so they are not exported and cannot be unset |
| `sound.mute` | `on`, `off` |
| `sound.microphone` | The name of a device to record from. Without a desktop only, as its volume |
| `display` | `automatic`, or a display such as `DEL-A0B1-7`: its maker, its model and its number, or where it is plugged in. On a desktop always the latter, such as `HDMI-A-1` |
| `display.modes` | `none`, or how displays show something, such as `DEL-A0B1-7=1920x1080@59.94`. Without a desktop only. It counts at once, and nobody asks whether to keep it |
| `keyboard.layout` | `system`, or a layout such as `us`, `fr` and `de+nodeadkeys` |
| `keyboard.delay` | `200` to `1000`: after how many milliseconds a key repeats |
| `keyboard.rate` | `10` to `60`: how often it does so in a second |
| `mouse.speed` | `-5` to `5`. All about the mouse counts only without a desktop |
| `mouse.scroll` | `50`, `75`, `100`, `150`, `200` |
| `mouse.acceleration`, `.natural`, `.left-handed` | `on`, `off` |
| `gamepads.vibration` | `off`, `light`, `medium`, `strong` |
| `background-music.everywhere`, `.games`, `.video`, `.comics` | `default`, `off`, or a file |
| `folders.games`, `.video`, `.music`, `.comics`, `.playlists`, `.thumbnails` | One or more folders, or `none` |
| `theme.games`, `.video`, `.music`, `.comics` | The folder name of a theme |
| `key.tmdb`, `key.comicvine`, `key.rawg` | Read from the input |
| `games.scale` | `1`, `2`, `4`, `6`, `8` |
| `games.antialiasing` | `0`, `2`, `4` |
| `games.aspect` | `core`, `4:3`, `16:9`, `square-pixels`, `stretched` |
| `games.mode` | `fullscreen`, `decorated` |
| `games.integer-scale`, `.smooth`, `.resume`, `.rewind` | `on`, `off` |
| `games.fast-forward` | `2`, `3`, `4`, `6`, `8`, `10` |
| `games.run-ahead` | `0` to `4` |
| `video.audio-language`, `video.subtitle-language` | A code such as `en` or `vi` |
| `video.subtitles`, `.fill`, `.deinterlace`, `.resume`, `.hardware-decoding`, `.passthrough` | `on`, `off` |
| `video.subtitle-size` | `50` to `200`, in the steps of the interface |
| `video.shape` | `file`, `4:3`, `16:9`, `2.35:1` |
| `video.mode` | `fullscreen`, `decorated` |
| `music.replay-gain` | `off`, `track`, `album` |
| `music.gapless` | `on`, `off` |
| `music.mode` | `fullscreen`, `decorated` |
| `comics.direction` | `ltr`, `rtl`, `strip` |
| `comics.fit` | `screen`, `width` |
| `comics.background` | `black`, `gray`, `white` |
| `comics.mode` | `fullscreen`, `decorated` |
| `comics.two-pages`, `.cover-alone`, `.split-wide`, `.crop` | `on`, `off` |

What is set for games can be set for one console too, as in `games.playstation-2.scale`. The name is that
of the console in Credenza, in small letters and with `-` for spaces. A console has two more: `emulator`,
which is `retroarch` or an emulator that is installed, and `widescreen`. Credenza takes these for any console, and what plays does what it can.

**Keys are never shown or exported**, only whether there is one. They cannot be given on the command line,
where others could see them.

Not here, and set in Credenza: what counts for a single game or collection, the buttons and dead zones of gamepads, cores and
shaders, the shelves of Home, the colors and layouts of themes, and leave to record the screen.

## Asking over D-Bus

A running Credenza is `io.github.magiskboy.Credenza` on the session bus. One with a data folder of its
own has a longer name that begins like that. Its method `Run` is how the commands above get to it. It is for
them, and can change with any version, so scripts should use the commands.
