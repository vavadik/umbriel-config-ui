# Umbriel Settings

A desktop app for configuring the [Umbriel](https://github.com/noctalia-dev/umbriel) Wayland compositor.

**Status: getting ready for the first release.**

![The Appearance section, with sliders, switches and the file each setting comes from](docs/images/appearance.png)

![The Displays section, with the monitors drawn as they stand on the desk](docs/images/displays.png)

![The curve editor, with two points to drag and their values](docs/images/curve.png)

![The Keybinds section, with keys, what they do and the file each one comes from](docs/images/keybinds.png)

![The Window Rules section, with one rule open](docs/images/window-rules.png)

![Importing a config, with its commands and every changed setting](docs/images/import.png)

## What works now

- Change a setting and Umbriel uses it at once. Undo takes back any change made since the app started, and Reset returns a setting to its default.
- Arrange your monitors by dragging. They snap to each other, and gaps the pointer can't cross are explained. "Identify" shows each monitor's name on it.
- Turn a monitor on or off, and choose its resolution, refresh rate, scale and rotation. Nothing changes until you press "Apply", so several changes happen in one step.
- Settings follow a monitor to any port, or stay with the port, as you choose.
- Risky display settings, such as resolution or rotation, are tried for 15 seconds first. If you don't choose "Keep", the old setting comes back.
- Add, copy, reorder and delete window rules, layer rules, scratchpads, workspaces, input devices and more. A window rule can start from an open window, and shows how many open windows it matches.
- Add, rename and delete displays, curves, springs, effects and environment variables. Names that are still in use can't be removed.
- Keybinds: record keys that are already in use, find a keybind by pressing it, pick actions from a list. Two spellings of the same keys are marked. Keybinds from Noctalia can be turned off.
- Shape animation curves by dragging, and watch them move.
- Add, remove and reorder the files your config includes, after seeing what that changes.
- Export your config to one file, and import it on another computer. Restore any backup.
- Every setting your installed Umbriel knows, in 18 sections. New settings appear by themselves after an Umbriel update.
- The value Umbriel is using, and the file that sets it.
- Search by name, description or TOML path, and "Only my changes".
- Config errors with file and line. Umbriel checks every change before it is saved.
- Changes made in a text editor appear by themselves.
- The app uses Umbriel's colors and follows them live.
- "Smooth scrolling" under App Settings, off by default.

Still needs a text editor: lists written on one line, such as `window_rule = [{ ... }]`.

Keybinds with "Work in every app" also run while you record a shortcut. A window rule can keep the app from recording; you can always type the keys.

## Install on Arch Linux

There is no release yet, so `makepkg` can't download one. Until then, [run it from the repository](#run-it-from-the-repository).

Once version 0.1.0 is released:

```sh
git clone https://github.com/vavadik/umbriel-config-ui.git
cd umbriel-config-ui/packaging
makepkg -si
```

Then start "Umbriel Settings" from your app launcher.

To remove it:

```sh
sudo pacman -R umbriel-settings
```

Your settings stay, because Umbriel reads them itself: the folder `~/.config/umbriel/umbriel-settings/` and the line in `config.toml` that includes it. The backups in `~/.local/state/umbriel-settings/` stay too.

To go back to your config from before the app, restore the backup marked "First" before you remove the app.

To drop only what is in that folder, first delete the line in `config.toml`, then the folder. In the other order, Umbriel can refuse your config. Curves, effects and rules saved in the folder are gone then, so check that your other files don't use them.

## Run it from the repository

You need:

- Umbriel
- `webkit2gtk-4.1`
- Rust 1.92 or newer, Node.js 26, pnpm

```sh
pnpm install
pnpm tauri dev
```

To build and start the release version:

```sh
pnpm tauri build --no-bundle
./src-tauri/target/release/umbriel-settings
```

## Your files

A setting is saved in the file that already sets it, and the rest of that file stays as it is, comments included. Settings that no file sets yet go into `~/.config/umbriel/umbriel-settings/`, and one line in your `config.toml` includes that folder. The app never changes `noctalia.toml`, because Noctalia overwrites it.

Before the first change in each run, the app copies your config files to `~/.local/state/umbriel-settings/backups/`. It also does this before every import and restore. It keeps the first copy and the newest 20.

"Files & Backups" lists the copies, and "Restore..." brings one back. This also works when your config has an error. To restore one without the app:

1. Open the folder with the date you want. `manifest.json` says where each copy came from.
2. Copy the files back to those places. Umbriel notices by itself.

## Move your config to another computer

1. Under "Files & Backups", choose "Export..." and save the file.
2. On the other computer, choose "Import..." there and pick the file.
3. Choose "Replace my config", or "Add settings to mine" to take only some sections.
4. Look through the changes, then confirm. Undo takes the whole import back.

Displays and the graphics card differ between computers, so an import leaves yours alone unless you tick them. If a connected display changes, you have 15 seconds to choose "Keep" before everything goes back.

An export has the files your config is made of, and the shaders and similar files it uses from the config folder. `noctalia.toml` is never in it.

**Before you share an export:** it shows your commands, environment variables, window rules and comments. These can contain passwords, names and paths. The export dialog lists the commands and variables, and you can leave out any of them. Comments are exported as they are.

**Before you import from someone else:** keybinds and some settings run commands. The app shows every new command first and runs none of them itself, but Umbriel will once you import them.

## Smooth scrolling

WebKitGTK, which draws the window, can be limited to about 60 frames per second even on faster displays. "Smooth scrolling" removes the limit by starting the app with `WEBKIT_DISABLE_DMABUF_RENDERER=1`. It uses more CPU while something moves, and needs an app restart.

If you set that variable yourself, it overrides the switch. `0` keeps WebKit's default.

## Documentation

- [Design](docs/superpowers/specs/2026-12-29-umbriel-settings-design.md)
- [Stage 1 plan](docs/superpowers/plans/2026-12-29-stage-1-foundation.md)
- [Stage 2 plan](docs/superpowers/plans/2026-12-29-stage-2-saving.md)
- [Stage 3 plan](docs/superpowers/plans/2026-12-29-stage-3-lists-and-keybinds.md)
- [Stage 4 plan](docs/superpowers/plans/2026-12-29-stage-4-import-and-export.md)
- [First release plan](docs/superpowers/plans/2026-12-30-first-release.md)
- [Contributing](CONTRIBUTING.md)

## Credits

Setting descriptions are based on Umbriel's user documentation (MIT licence).

## Licence

[MIT](LICENSE)
