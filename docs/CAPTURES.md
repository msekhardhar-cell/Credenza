# Pictures and videos of the screen

Credenza takes pictures and makes videos of the whole screen: of Credenza itself and of every player and emulator that it
starts (ADR-0064). The names of the buttons are those of an Xbox gamepad; what counts is where a button is.

| Buttons | |
|---|---|
| Select + X | Take a picture |
| Select + Y | Begin a video; the same again ends it |

Hold Select and press the other. Each is heard: a picture, a video that begins, and one that is saved. During a video a
picture is taken without a sound, which would be in the video. While Credenza is on the screen there is a red dot beside the
time as long as a video is made. It goes on when something else is opened or left.

## Allowing it

The system asks once whether Credenza may record the screen: with **Settings › Interface › Screen capture**, or when the
buttons are pressed in Credenza. Choose the screen there with a mouse or a keyboard. Before that, nothing is captured in a
game, and Credenza says so afterwards. Turning the setting off forgets it.

## Where they are

| | |
|---|---|
| Pictures (PNG) | `Credenza` in your folder for pictures |
| Videos (MKV, H.264 and Opus) | `Credenza` in your folder for videos |

There they are by what they show, such as `Games/Annalog/2026-12-26 14-05-00.png`, and in `Credenza` for Credenza itself. The files are
all there is: move, rename or delete them as you like. Credenza leaves this folder out when it looks for videos.

F8 in RetroArch takes a picture without what is around the game, which is in `Games`.

## The tab Captures

It is there once there is a picture or a video, with the newest first.

| Button | |
|---|---|
| A | Show the picture on all of the screen, or play the video |
| Left and right | In a picture: the one before and after |
| B | Back |
| Select | The menu, to delete it |

## Limits

- Videos need a graphics card that encodes H.264, through NVENC or VA-API. Pictures work without.
- What is heard on the device chosen for the sound is in the video, music from other programs included.
- What the system shows over a game is in the picture as well, such as a notification.
- The game gets the presses of Select and X or Y too. RetroArch does nothing with them, but the game may.
- It works on Linux, where the desktop has the ScreenCast portal. It was tried with GNOME.
