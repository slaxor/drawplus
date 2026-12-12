# drawplus

A small vector drawing program in the style of Draw (and later DrawPlus)
on RISC OS: it reads and writes RISC OS Draw files (filetype &AFF, here
usually `name,aff`), with the RISC OS look and feel from
[wimp](https://github.com/slaxor/wimp).

## Layout

- `lib/` — `drawplus`: Draw file format, rendering (tiny-skia),
  editing, the editor window; toolkit independent
- `gui/` — the `drawplus` binary (winit + softbuffer via `wimp`)

## Use

```sh
drawplus [file,aff...]
drawplus --help        # mouse, tools, keys and commands
```

Menu (middle button) opens the window menu: Misc, Save, Style, Enter
(tools), Select, Transform, Zoom, Grid. The toolbox at the left chooses
tools. Keys and menus can be changed in `~/.config/drawplus/{keys,menus}`
(`$XDG_CONFIG_HOME/drawplus`, on Windows `%APPDATA%\drawplus`), in Zap's
Keys and Menus syntax; the bundled ones are in `lib/assets/`.

Text in RISC OS fonts is drawn with similar system fonts: Homerton as
sans, Trinity as serif, Corpus as monospace, found with `fc-match`
(fontconfig) or, on Windows and macOS, Arial, Times New Roman and Courier
New. Without them text falls back to the bitmap system font.

Sprites, transformed sprites, JPEGs and text areas are drawn; text
areas understand the common escapes (`\F`, `\<n>`, `\C`, `\A`, `\L`,
`\P`, `\M`) and flow into their columns, and are kept unchanged when
saving. Double-click a path to edit its points.

Layers work as in DrawPlus: each object sits on one of 32 layers, stored
in bits 8 to 12 of its object type word, so DrawPlus sees the same
layers. Layer names, hidden and locked layers are kept in an object of
type &4C of drawplus' own (DrawPlus' own settings format is not
published); other programs skip it.

## Build & test

```sh
nix develop
just lint
just test
just run some,aff
just render some,aff out.ppm 1200
```

## License

GPLv3, see [LICENSE](./LICENSE). The bundled Spleen font is BSD-2, see
[LICENSE.spleen](./LICENSE.spleen).
