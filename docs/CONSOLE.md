# Credenza without a desktop

There is an image of a whole machine that starts into Credenza, see [`IMAGE.md`](./IMAGE.md). On a machine of your own without a desktop, log in at the console and start it:

```sh
hub-desktop
```

It has the whole screen then, with everything that it opens. If a desktop runs, it is a window there, as always.

Going back on *Home* asks whether to leave. *Leave* leads back to the console, and ends what is still played. *Restart computer* and *Turn off computer* do so once everything is saved; they are there if your
user may do that without a password, as with Fedora. If another program is against it just then, Credenza stays and says why.

## What it needs

- Linux with systemd. It was tried on Fedora 44, in a virtual machine only: no real graphics card, display or gamepad yet.
- A login at the machine itself. Over SSH nobody gives it the screen.
- The drivers of the graphics card (`mesa-dri-drivers`), `libseat`, `libinput`, and PipeWire with WirePlumber for sound.
- NetworkManager for networks and BlueZ for Bluetooth. That a network wants you to sign in on a page is only noticed if NetworkManager looks for it, as with Fedora's
  `NetworkManager-config-connectivity-fedora`.
- A build from the sources, see [`DEVELOPMENT.md`](../DEVELOPMENT.md). The Flatpak is for desktops.

## Displays

It shows on one display: one that is plugged in from outside, or else the one that is built in, with the resolution that the display
prefers. Displays can be plugged in and out while something is played. If there is none, everything goes on, and shows once there is.

*Settings › Display* has another one, another resolution or another refresh rate. It asks whether to keep that, and goes back after 15 seconds if nobody answers, as you may not see anything then. What you choose is
used again whenever that display is plugged in. A video of the screen that is being recorded ends when the resolution changes, and is saved.

With a graphics card beside the one in the processor, the one that the display is plugged into does all the work, so games are as fast as that one is. If both have a display, it is the one you
choose in *Settings › Display*, or else that of the card that is plugged in. Credenza starts anew to go from one card to the other, which it never does while something is played.

## Keyboard, mouse and gamepads

*Settings › Input* has the layout of the keyboard, which is that of the system at first, how keys repeat, and how the mouse is. The dead zone and
the vibration of a gamepad count from the next game that RetroArch plays; other emulators have settings of their own, and so do games for the PC.

## Sound

*Settings › Sound* is that of the whole machine here: what everything is played on, how loud it is, and the microphone. Everything that sound can come out of is in the list, a television
too that is plugged in just now. What you choose is used again whenever it is plugged in. If it is pulled out, everything goes on with what is left, but music pauses, as PipeWire asks it to.

## Network and Bluetooth

*Settings › Network* has the Wi-Fi networks around. A network that you join is kept for your user, with its password, by NetworkManager; Credenza stores neither. Networks of a company, which want a
name and a certificate, are in the list but cannot be joined here. An address of your own is only kept if the gateway answers with it.

*Settings › Bluetooth* looks for devices as long as the page is open. A device that shows a code asks whether both are the same; for a keyboard, the code is shown to be typed on it.

## Keys

| | |
|---|---|
| Ctrl+Alt+F1 to F12 | Another console. What is played goes on, and is there when you come back |

## If something goes wrong

- *It does not start:* the reason is on the console.
- *Something else goes wrong:* the log is in the journal, `journalctl --user -t credenza` for Credenza itself and `journalctl --user -t hub-compositor` for the screen.
- *It hangs:* go to another console, log in, and end it with `pkill hub-desktop`. The first console is back then.

## What does not work

- Suspending, and turning the display off when nobody is there.
- Programs that only know X11: there is nothing to show them.
- HDR, and more than one display at a time.
- Two graphics cards that are both plugged in. One beside the one in the processor works.
