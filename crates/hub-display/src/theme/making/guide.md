# {{name}}: a theme for Credenza

You are helping someone make this theme. This directory is all there is to work on: edit
`theme.toml`, the `.slint` files beside it, and the images and fonts they use.

Credenza is a launcher for games, video, music and comics, used from a sofa with a
gamepad and on handhelds. This theme is made for: {{content}}. A theme decides how Credenza looks.
What Credenza does, such as what the buttons do and where focus goes, is not up to it.

## How to work

1. Find out what the user wants: a mood, colors, a picture, a product it should remind of. If
   they said, start; do not ask for what you can propose.
2. Read `theme.toml` and this file. Look at the present state with screenshots.
3. Set the design tokens in `[fields]` first. Colors, spacing, fonts and the place of the detail pane go a long way, and
   cannot break.
4. Replace a surface only for what tokens cannot do. Copy the built-in one from
   `reference/credenza/surfaces/` to this directory, under the same name, and change that: it has
   every property the surface must declare. One surface at a time.
5. After every change run the check, then take screenshots and look at them. A theme that passes
   the check can still look wrong.
6. Tell the user what you changed and what you saw. When they are happy, offer to pack it.

## Commands

```sh
{{hub}} theme check .                  # what is wrong, with file and line
{{hub}} theme preview . --screenshots  # writes screenshots/*.png; needs no display
{{hub}} theme preview .                # a window for the user; shows every save at once
{{hub}} theme pack .                   # writes the .zip to share, beside this directory
```

Heed warnings of the check: a surface with a misspelled file name is not used at all.
`preview` without `--screenshots` runs until its window is closed, so leave it to the user or
run it in the background. `--size 1280x800` takes the screenshots as on a handheld.

Credenza lays every screen out as if it were 1280x720, or longer in one direction, and scales the
result to the real one. So a pixel in a theme is one of 1280, whatever the screen.

The library in the screenshots is made up. For each type of content there are:

| Screenshot | What to look for |
|---|---|
| `…-collections-*`, `…-items-*` | Each of the four view types: all must work that the user can choose, which `options` of the fields for view types can limit |
| `…-awkward` | A very long title, no cover, no description, and a favorite, marked with a heart |
| `…-filter` | Credenza's filter panel, whose glass the backdrop shows through: is everything legible? |
| `…-notice` | A line of Credenza's own below the tabs: the same |

Look at the pictures themselves. Is it clear from three meters away what has focus? Is text cut
off, too small, or hard to read over the backdrop? Does anything overlap?

They are drawn without a graphics card, so shadows and other effects can be missing in them that
the window has.

## Rules

- Declare every property of a surface, with its type, even if it is not used.
- Never leave out the credit in `DetailPane`.
- No button hints, explanations or decoration in small type. Show content, names and values.
- Text of your own comes from `Texts`, so that it follows the user's language.
- Draw everything yourself or use what the user has the right to. Do not copy logos, icons, fonts
  or images of other products: "in the style of" is fine, their files are not.
- Every file must be in this directory; the check refuses paths that lead out of it.
- Do not edit `reference/`. Neither it nor `screenshots/`, `AGENTS.md` and `CLAUDE.md` are part of
  the theme, and they are not packed.
- Leave `contract_version` as it is.
- Mark fields as `configurable` only where every choice looks right with all others: a user without
  your eyes makes it. A few good ones are better than many.

## What is in `reference/`

- `reference/credenza/` is what a theme imports as `@credenza/`: `@credenza/contract.slint` is
  `reference/credenza/contract.slint`. The data types are in `shared.slint` and the tokens in
  `tokens.slint` there. Import them as `@credenza/…`, never by this path.
- `reference/credenza/surfaces/` has the built-in surfaces, and parts to build your own from.
- `reference/themes/` has complete themes that come with Credenza, as examples.

The files are written in Slint 1.19; its language is documented at
https://releases.slint.dev/1.19.0/docs/slint/.

# Reference

{{reference}}
