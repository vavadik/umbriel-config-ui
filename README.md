# Umbriel Settings

A desktop app for configuring the [Umbriel](https://github.com/noctalia-dev/umbriel) Wayland compositor.

**Status: in development, read-only.** The app shows your settings but doesn't change them yet. Editing comes in the next stage.

![The Appearance section, with sliders, switches and the file each setting comes from](docs/images/appearance.png)

## What works now

- Every setting your installed Umbriel knows, in 18 sections. New settings appear by themselves after an Umbriel update.
- The value Umbriel is using, and the file that sets it.
- Search by name, description or TOML path, and "Only my changes".
- Config errors with file and line.
- The app uses Umbriel's colors and follows them live.
- "Smooth scrolling" under App Settings, off by default.

Appearance and General have descriptions. The other sections still use names made from the setting's key.

## Requirements

- Umbriel
- `webkit2gtk-4.1`
- To build: Rust 1.92 or newer, Node.js 26, pnpm

## Run it

```sh
pnpm install
pnpm tauri dev
```

To build and start the release version:

```sh
pnpm tauri build --no-bundle
./src-tauri/target/release/umbriel-settings
```

## Smooth scrolling

WebKitGTK, which draws the window, can be limited to about 60 frames per second even on faster displays. "Smooth scrolling" removes the limit by starting the app with `WEBKIT_DISABLE_DMABUF_RENDERER=1`. It uses more CPU while something moves, and needs an app restart.

If you set that variable yourself, it overrides the switch. `0` keeps WebKit's default.

## Documentation

- [Design](docs/superpowers/specs/2026-12-29-umbriel-settings-design.md)
- [Stage 1 plan](docs/superpowers/plans/2026-12-29-stage-1-foundation.md)
- [Contributing](CONTRIBUTING.md)

## Credits

Setting descriptions are based on Umbriel's user documentation (MIT licence).

## Licence

[MIT](LICENSE)
