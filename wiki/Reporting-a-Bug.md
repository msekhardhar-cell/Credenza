Bugs and ideas go to the [issue tracker](https://github.com/zen8labs/Credenza/issues). English and Vietnamese are both fine.

## Before you report

1. Install the latest [canary](Installation#canary). The bug may be fixed already.
2. Look through [Troubleshooting](Troubleshooting) and the [open issues](https://github.com/zen8labs/Credenza/issues).
3. For a game, find out whether it also fails with another core or emulator, or in the emulator without Credenza. If so, it is a bug of the emulator, and best reported there.

## What to include

- **What you did, what you expected and what happened.** Steps that show it every time help the most.
- **The version:**

  ```sh
  flatpak run io.github.magiskboy.Credenza --version
  ```
- **How it is installed:** Flatpak, bootable image or from source.
- **Your system:** distribution, desktop, and whether it uses Wayland or X11.
- **Your graphics card and gamepad**, if they could matter.
- **The log**, see below.
- **A screenshot or recording**, if it is visible. **Select + X** and **Select + Y** [make them](Captures).

Do not attach games, BIOS files or other copyrighted content. Naming the title, region and file type is enough.

## Getting the log

```sh
flatpak run --env=RUST_LOG=debug io.github.magiskboy.Credenza 2>&1 | tee credenza.log
```

Repeat what went wrong, quit Credenza, and attach `credenza.log`.

> [!IMPORTANT]
> The log has the names and paths of files in your library. Read through it before you post it, and remove what is private.
