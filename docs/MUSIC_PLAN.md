# Plans for music

Everything that was on this list is there: see [`MUSIC_PLAYER.md`](./MUSIC_PLAYER.md), and ADR-0054 to ADR-0061 in
[`DEVELOPMENT.md`](../DEVELOPMENT.md).

## Not planned

- **Crossfade.** Two tracks would have to play at once, while the player has one pipeline that goes from one to
  the next without a gap. It was put off in ADR-0038.
- **Internet radio, Spotify and YouTube.** Hub is for what is in the library.
- **Lyrics from the internet.** They would need the titles of tracks to be sent out. First see how far `.lrc`
  files and tags go (ADR-0054).
