# A machine that is Credenza

The image has Linux and Credenza on it, and nothing that they do not need. Written to a drive, it makes a computer that starts into
Credenza: no desktop, no password, no command to type. On a computer with a desktop, install the Flatpak instead.

**Writing it erases the whole drive**, with all systems and files on it.

## What it needs

- A 64-bit computer (x86-64) that starts by UEFI, as all have since about 2012.
- Graphics by Intel or AMD. With a card by NVIDIA there is a picture, but the processor draws it, so films and older games at most.
- A drive of 16 GB or more, and 4 GB of memory.

## Writing it

1. Download `credenza-<version>-x86_64.img.xz`, and compare its checksum.
2. Write it to the drive with [Fedora Media Writer](https://fedoraproject.org/workstation/download), [balenaEtcher](https://etcher.balena.io) or
   [Rufus](https://rufus.ie), which all take the file as it is. On Linux:
   ```sh
   xz -dc credenza-<version>-x86_64.img.xz | sudo dd of=/dev/<drive> bs=4M oflag=direct status=progress
   ```
3. Start the computer from that drive. The first start takes the rest of the drive into use.

Do not keep two drives with the same image plugged in: they cannot be told apart.

## Leaving it, and helping yourself

Going back on *Home* asks whether to leave, restart or turn off. *Leave* leads to a command line, as the user `credenza`, and `exit` starts Credenza again. If Credenza fails three times
within a minute, the command line is there too, and says where to look for the reason.

Nobody can become `root` there, as nobody has a password, and nothing listens to the network. Whoever has the computer in front of them can still get in, as with any other: hold *Esc* or *Shift* while it
starts, press `e`, add `init=/bin/bash` to the line that begins with `linux`, and press Ctrl+X.

The same menu has the kernels from before the last updates.

## Making it

```sh
packaging/image/build.sh            # target/image/credenza-<version>-x86_64.img.xz
packaging/image/build.sh --quick    # only for a virtual machine
scripts/vm/image.sh new && scripts/vm/image.sh start
```

It takes podman, and nothing is installed on your machine. `scripts/vm/image.sh` without anything says what else it does.
