# A machine that is Credenza

The image has Linux and Credenza on it, and nothing that they do not need. Written to a drive, it makes a computer that starts into
Credenza: no desktop, no password, no command to type. On a computer with a desktop, install the Flatpak instead.

**Writing it erases the whole drive**, with all systems and files on it.

## What it needs

- A 64-bit computer (x86-64) that starts by UEFI, as all have since about 2012.
- Graphics by Intel or AMD. **AMD was not tried on a real card yet.** With a card by NVIDIA there is a picture, but the processor draws it, so films and older games at most.
- A drive of 16 GB or more, and 4 GB of memory.

## Writing it

You need another computer, and the drive in it or plugged into it: an SSD in a USB case, or a USB stick that is fast enough.

1. Download `credenza-<version>-x86_64.img.xz` and the file with the same name and `.sha256` from the [releases](https://github.com/zen8labs/Credenza/releases).
2. Compare the checksum:

   | | |
   |---|---|
   | Windows, in PowerShell | `Get-FileHash credenza-<version>-x86_64.img.xz` |
   | macOS | `shasum -a 256 credenza-<version>-x86_64.img.xz` |
   | Linux | `sha256sum -c credenza-<version>-x86_64.img.xz.sha256` |

3. **Unplug every other drive that you do not want to lose.** Then write the file, as it is, to the drive:
   - Windows: [Rufus](https://rufus.ie) or [balenaEtcher](https://etcher.balena.io). When Windows offers to format the drive afterwards, say no.
   - macOS: balenaEtcher. When macOS says that it cannot read the drive, choose *Eject*.
   - Linux: balenaEtcher, or this, where `/dev/<drive>` is what `lsblk` calls the whole drive:
     ```sh
     xz -dc credenza-<version>-x86_64.img.xz | sudo dd of=/dev/<drive> bs=4M oflag=direct status=progress
     ```
4. Start the computer from that drive. Most show a list of drives if you hold F12, F11, F8 or Esc right after turning them on. The first start takes the rest of the drive into use.

Do not keep two drives with the same image plugged in: they cannot be told apart.

## The first start

A sheet asks for what a new computer needs: keyboard, network, time zone, display, sound. Leave out what is right already, and choose *Start*. All of it is in *Settings* too.

As soon as there is a network, Credenza downloads the emulators, the browser and the codec for most videos, some 700 MB. You can play meanwhile.

## Games, films, music and comics

Plug in a USB stick or drive, and it is opened by itself.

- **To copy from it:** *Settings › Utilities › Files*.
- **To leave them there:** *Settings › Library*, a type, *Add a folder*. The drive is the first in the list. When it is plugged in again later, what is on it is there again.
- **Before you unplug it:** *Settings › Utilities › Take out …*, and wait until it says that you can.

## What does not work

- *Settings › Utilities › Hardware* says what this computer has, and what lacks a driver.
- **Videos in H.265 (HEVC)** are not played. Those in H.264, AV1 and VP9 are.
- H.264 is played by the OpenH264 Video Codec provided by Cisco Systems, Inc., which Credenza downloads from there. *Settings › Video* turns it off. Its license is in `/usr/share/licenses/credenza/openh264.txt`, and
  [here](../packaging/rpm/licenses/openh264.txt).

## Drivers

Everything needed to show a picture is there. Fedora leaves out what makes videos in H.264 on graphics cards, so for videos of the screen, cards by Intel and AMD need drivers from
[RPM Fusion](https://rpmfusion.org), another collection of packages for Fedora. They are open source, and 10 to 15 MB to download.

- Credenza asks once whether to install them. *Settings › Utilities › Hardware* has them too, and says whether the screen can be recorded.
- They are installed like an update, see below, and work after a restart.
- *Not out for this version yet* means that RPM Fusion has not followed the last update of Fedora. Try again after some days.

## Updating it

*Settings › Utilities › Update the system* looks for updates of Credenza and of everything else. Choose it again to install them, and once more to restart. You can play meanwhile.

- The update is made in a copy, so nothing happens if the power goes or the network breaks off.
- If Credenza does not run after it, the computer goes back to how it was before, by itself. If the screen stays black for some minutes, turn the computer off and on again.
- The same happens if the graphics card does not draw any more after it.
- *Undo the last update* is for one that works, but not as you like. Your content and settings stay in both cases.
- Known networks and paired gamepads stay too.

## Leaving it, and helping yourself

Going back on *Home* asks whether to leave, restart or turn off. *Leave* leads to a command line, as the user `credenza`, and `exit` starts Credenza again. If Credenza
fails, the command line is there too, and says where to look for the reason.

Nobody can become `root` there, as nobody has a password, and nothing listens to the network. Whoever has the computer in front of them can still get in, as with any other: press *F4* a few times while it
starts, press `e`, add `init=/bin/bash` to the line that begins with `linux`, and press Ctrl+X.

The same menu has *Before the last update*, for when Credenza runs and shows nothing.

## What it is made of

Packages of Fedora, unchanged, and those of Credenza. Those of RPM Fusion are only there once you have agreed to that. It is not made by the Fedora Project, which does not support it either. Each release has a list of all packages, whose source is in the
[repositories of Fedora](https://src.fedoraproject.org), and their licenses are in `/usr/share/licenses`.

## Making it

```sh
packaging/image/build.sh            # target/image/credenza-<version>-x86_64.img.xz
packaging/image/build.sh --quick    # only for a virtual machine
scripts/vm/image.sh new && scripts/vm/image.sh start
```

It takes podman, and nothing is installed on your machine. `scripts/vm/image.sh` without anything says what else it does.
