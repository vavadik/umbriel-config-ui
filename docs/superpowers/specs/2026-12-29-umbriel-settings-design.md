# Umbriel Settings: design

Status: draft, awaiting approval

Items marked **(my call)** were chosen by Claude and not discussed in detail. Everything else was requested or agreed in conversation.

## Intent

A desktop app for configuring the [Umbriel](https://github.com/noctalia-dev/umbriel) Wayland compositor. It shows every setting by section with a suitable control, and saves changes into the user's own TOML files.

Assumed reason (stated twice, not confirmed or corrected): finding and tuning settings without digging through the docs, for other Umbriel users as well as the author.

## Goals

- Show every option from `umbriel config schema --json`, including options added by future Umbriel versions, without an app release.
- Offer a suitable control for every schema type.
- Edit settings and lists where they already live, keeping comments and formatting.
- Match Umbriel's colours, live.
- Look and behave like Noctalia's settings window.
- Never leave the user with a config that is worse than before the save.

## Non-goals

- Replacing Noctalia's settings, or configuring anything other than Umbriel.
- A separate theme file for the app. Umbriel's colours replace that original requirement.
- Umbriel's `--overrides` file. It needs a launch flag.
- Editing a config selected with `umbriel -c <path>`. The first release supports the default lookup path only. **(my call)**
- Languages other than English in the first release. The groundwork for them is in scope (see Languages).
- Live preview while a slider is being dragged, in the first release. **(my call)**

## Anti-goals

The app has failed, even if it technically works, if it:

- loses a comment or reorders unrelated lines
- hides a setting because nobody has written a description for it
- shows a value that differs from what Umbriel is using, without saying so
- makes hand-editing the config harder than before

## Constraints (verified against Umbriel 1.1.0, revision 5bc9c29)

**Schema.** 719 entries, each with `path` and `type`, and optionally `format`, `values`, `min`, `max` and `default`. It has no descriptions and no "restart required" flag. `<name>` marks a user-chosen key; `[]` marks list entries.

**Dump.** `umbriel config dump` returns `base`, `overrides`, `runtime_overrides`, `effective` and `overrides_path`. `base` and `effective` report every plain schema key, normalised to one form. It does not say which file a value came from, and it needs a running Umbriel. If the files are broken it reports the last working config, or built-in defaults when the error was there at startup.

**Merge order.** `include.files` in order, then `include.optional.files` in order, then the including file itself. Includes nest up to 32 levels. For repeated keys:

| Kind | Result |
|---|---|
| Table | Merged by key |
| Single value or plain array | Last one wins |
| List of tables (`window_rule`, `scratchpad`, ...) | Entries accumulate |
| Empty array | Clears what came before |

**Validation.** `umbriel config validate --json -c <path>` returns `valid`, `path` and `diagnostics` (`severity`, `message`, `file`, `line`, `column`). `valid` is false for warnings too, so it can't be used as a yes/no gate.

**Reload.** Umbriel notices changed files by itself, in about 160 ms. A wrong type or a number out of range is only a warning: the value is ignored or clamped.

**Rotation and resolution stick.** Umbriel applies `transform` and `mode` only when they are set. Clearing them, as a temporary value or in a file, leaves the display as it is until the old value is set again.

**DRM.** If an included file defines `[drm]`, the main file must declare it too. Umbriel also rejects any config that has `[drm]` while an optional include is missing.

**Noctalia.** Its optional template writes `noctalia.toml` (colours plus a scratchpad window rule) and puts it last in `include.optional.files`.

**Useful commands.** `umbriel complete -- msg ''` lists actions as `name<TAB>description`. `umbriel windows --json` and `umbriel outputs --json` list open windows and displays. `umbriel subscribe theme` streams colours and corner radius as JSON lines, starting with the current ones.

## Approaches

**Where to save a change to an existing setting:**

1. **Where it is already set (chosen).** Each setting lives in one place, and the app never competes with `config.toml`. The app does modify the user's files.
2. App folder first, editing user files only for lists. Leaves stale values in the user's files, and anything in `config.toml` still beats the app.
3. Import everything into an app-owned layout. Tidiest, but comments must be migrated or lost.

Option 1 was picked because lists must be edited in place anyway, so one rule covers everything.

**Screen layout:** Noctalia's settings window was chosen as the model from a screenshot. A clickable mockup of Appearance, Window Rules and Keybinds was approved.

## How it works

### Name and files (my call)

The app is "Umbriel Settings", binary `umbriel-settings`.

```
~/.config/umbriel/
  config.toml                  user's file; gains one include entry when first needed
  general.toml, ...            user's files, edited in place
  noctalia.toml                Noctalia's file, never edited
  umbriel-settings/
    index.toml                 includes the files below that exist
    appearance.toml, ...       one per top-level schema key, created when needed
~/.local/state/umbriel-settings/
  backups/<timestamp>/         copies of config files, plus a manifest of original paths
```

The single include entry is `umbriel-settings/index.toml` in `include.optional.files`, placed before `noctalia.toml` if present.

`index.toml` lists only files that already exist. A new section file and its entry in `index.toml` (and the first entry in `config.toml`) are staged, validated and saved together.

### Loading

1. Run `config schema --json`, `config validate --json` and `config dump`.
2. Read the config files by following includes with Umbriel's rules, including `~` and environment variables.
3. Work out which file last sets each value, and which file holds each list entry.
4. Show `base` values from the dump. Show list entries from the files, in merge order.

Special cases:

| Situation | Behaviour |
|---|---|
| Validation reports errors | List them with file and line; saving is disabled until fixed |
| Only warnings | Show them; saving stays enabled |
| Umbriel isn't running | Explain, with a Retry button |
| No user config exists | Offer to copy the packaged starting config, as Umbriel's docs recommend |
| A runtime override hides a value | "Temporarily overridden" label, with an action to clear it |
| Config has `[drm]` and an optional include is missing | Umbriel reports this as an error; the app names the missing file and offers to remove its include entry |
| File is read-only | Its settings are read-only, with the reason |
| Files and dump disagree about a list | That list is read-only, with a Reload action |
| Installed Umbriel is newer than the running one | Keys missing from the dump say "available after restarting Umbriel" |

### Saving

Changes save as they are made: switches and menus at once, sliders on release, text on Enter or on leaving the field. There is no Apply button. Each save shows a message with Undo. There are two exceptions: a new list entry or keybind stays a draft until it is added (see Lists), and risky display settings must be confirmed (see Display safety).

One save request can hold several changes, possibly across files. They are validated, saved and undone as one unit.

1. **Choose the file.** The one that sets the value now. If none does, `umbriel-settings/<key>.toml`. Unset `[drm]` keys go in `config.toml`.
2. **Check for outside edits.** If the file changed since it was read, reload and ask the user to repeat the change.
3. **Edit** with `toml_edit`, keeping the old value's surrounding comments.
4. **Guard.** Parse the result and confirm that only the intended value changed and no comment disappeared. Otherwise stop with an error. When a value is reset, a comment on the same line goes with it; comment lines above it stay. **(my call)**
5. **Validate a staged copy.** Write the changed file, and each file that includes it up to `config.toml`, as hidden siblings with include paths pointing at the copies. Siblings keep relative paths working. Compare diagnostics with those from before the change; any new one blocks the save and is shown beside the setting. Always delete the copies.
6. **Back up** all loaded config files before the first change in each run of the app. Keep the latest 20 backups, and always keep the very first.
7. **Replace each file atomically**, included files before the files that include them, writing through symlinks to their target and keeping permissions.
8. **Refresh** from a new dump and confirm that Umbriel uses the new value. If it doesn't, say so.

Saves run one at a time.

**Undo** restores the previous file contents, only if the file hasn't changed since. It lasts until the app closes, so besides the message there is an Undo button in the header, and Ctrl+Z. An undo that changes a connected display has the same countdown as the change itself. **(my call)**

**Reset** removes the value from every file the app may edit, so an earlier file's value doesn't resurface. The confirmation lists the files if there is more than one.

**Outside changes** to config files refresh the app automatically.

### Lists

This covers window rules, layer rules, security context rules, scratchpads, workspaces, input devices and effect passes.

- Entries are edited, duplicated and deleted in the file that holds them. A comment directly above an entry belongs to it: it moves with the entry and is deleted with it.
- **Drafts (my call).** Add and Duplicate open a draft card that exists only in the app, with Add and Cancel buttons. Nothing is written until Add, which saves the whole entry at once. Leaving the section keeps the draft; closing the app discards it after a warning. This matters because Umbriel applies a window or layer rule without conditions to everything, and rejects a scratchpad, workspace or device without its identifying field.
- Changes to an existing entry save immediately. Removing the last condition of a window or layer rule asks for confirmation first, since the rule would then match everything. Changes that only work together, such as switching a workspace from name to index, are saved as one request.
- New entries go in the app's folder. They load after other included files, but before anything in `config.toml` itself.
- Dragging within a file reorders it. Dragging next to an entry from another file moves the entry into that file. **(my call)**
- `noctalia.toml` entries are shown as read-only, labelled "Set by Noctalia".
- Lists written on one line, `window_rule = [{ ... }]`, are read-only, with a note to edit them by hand.

Keybinds are named keys, not a list, so they follow the normal saving rules, except that a new one starts as a draft. Deleting one removes it from every editable file. If it still comes from a file the app can't edit, the app writes `"unbind"` into `config.toml` instead: Noctalia's file loads after the app's folder and would win there. A keybind can't be added on keys that are taken; the app shows the other one.

Other named entries (monitors, environment variables, curves, presets, pools) can be added, renamed and deleted. Renaming or deleting one that other settings use asks first and lists those places, without changing them. The section of a connected monitor can't be renamed or deleted while it holds settings that need the countdown; they are reset first.

### Controls

| Schema type | Control |
|---|---|
| `bool` | Switch |
| `int`, `float` with a range | Slider and number field; number field only for very wide ranges |
| `enum`, or `string` with `values` | Menu |
| `string` | Text field |
| `color` | Colour picker with opacity, and a hex field |
| `string_array`, `float_array`, `int_array` | Editable list; checkboxes when `values` exists; X/Y fields for `position` |
| `enum_or_array` | Checkboxes |
| `string_or_string_array` | List that saves a single string when it has one entry |
| `int_or_string`, `int_or_string_array` | Choice of kind, then the matching control |
| `float_or_table`, `string_or_table` | Simple form with a "more options" expander |
| `map` | Named entries with add, rename and delete |
| `array_of_tables` | List of collapsible cards |
| Anything unknown | Raw TOML field, still validated |

In stage 2, arrays and mixed types outside lists use the raw TOML field too. Their own controls come in stage 3. **(my call)**

The scroll wheel always scrolls the page and never changes a setting, even when a control has focus. This rules out the browser's own number and range inputs, and Reka UI's `NumberField` and `ColorField` unless their wheel handling is turned off. A test covers every control, and new controls must be added to it.

| Format | Extra help |
|---|---|
| `action` | Action picker from `umbriel msg --help`, which has the groups and argument forms; `umbriel complete` if that can't be read |
| `chord` | Press-to-record for the keyboard, a menu for mouse buttons and the wheel, and a text field for keys the app can't capture |
| `curve`, `effect` | Menu of built-in and configured names |
| `bezier` | Curve editor |
| `output_mode` | Menu of modes the display reports |
| `path` | File picker |
| `regex` | Validity check; in window rules, also a count of matching open windows |
| `accel_profile`, `pci_address` | Menu or plain text |

### Sections

Appearance, Colors, Animation, Effects, Layout, Workspaces, Overview, Displays, Input, Keybinds, Window Rules, Layer Rules, Scratchpads, Hot Corners & Edges, Capture, General, Advanced, and Files & Backups.

Sections come from top-level schema keys through a small mapping. Second-level tables become cards. An unmapped top-level key gets its own section with a readable name, so new Umbriel features always appear. `include` is managed in Files & Backups.

Shared parts of every section:

- Search by name, description and TOML path, across all sections
- "Only my changes" switch, which hides everything still at its default
- File label and Reset link on each changed setting
- "Restart required" label where it applies

Custom screens:

- **Window Rules:** one-line summaries that open into "When a window matches" and "Do this"; add from an open window; count of matching windows.
- **Keybinds:** grouped by the kind of action; record a shortcut; find by pressing keys; warn about duplicates, treating `Ctrl` and `Control` (and `Super`, `Logo`, `Win`) as the same.
- **Displays:** a visual page built as a separate late feature; see Displays page. Until then, displays use the standard controls.
- **Files & Backups:** the files in load order, which can be added, moved within their list and removed after a preview of what that changes; the app's own include line stays. Backups with Restore, and buttons to open files in an editor. Restore backs up the current state first, includes the displays unless the user says otherwise, and works like Replace below, also when the config has errors. Import and export are here too; see Import and export.

### Displays page

A separate feature, built after the first release (stage 5). The owner approved a clickable mockup on 2026-12-30: canvas on top, then the displays that are off, then the selected display's settings.

**Arrangement.** A canvas shows each monitor as a rectangle in proportion to its logical size (resolution after scale and rotation), with its name.

- Drag to place; edges and centres snap to neighbours. Arrow keys and X/Y fields do the same without a mouse.
- Warn when a monitor touches no other, because the pointer can't cross a gap, and when monitors overlap.
- Changing resolution, scale or rotation resizes the rectangle and keeps its neighbours attached.
- "Identify" shows each monitor's name on that monitor for three seconds, in a see-through fullscreen window. Tried in Umbriel: tiled windows slide aside and come back, and so does the focus.
- "Place automatically" removes `position`, so Umbriel places monitors from left to right. While it is tried, the monitors get the positions Umbriel would choose.
- Disabled monitors sit beside the canvas and can be turned on.

**Settings for the selected monitor**

| Group | Settings |
|---|---|
| Display | On/off, resolution, refresh rate, scale, rotation and flip, focus at startup |
| HDR and colour | `hdr`, `sdr_white`, `sdr_transfer`, `color_profile` (none, from the display, or an ICC file), `sdr_gamut`, `bit_depth` |
| Gaming | `vrr`, `tearing`, `direct_scanout` |
| Workspaces and layout | `workspaces`, `min_workspaces`, `cyclic_workspaces`, `workspace_axis`, `layout.*` |
| Effects | `screen_effect`, `screen_cast_effect` |

Any `output.<name>` setting the page doesn't know appears under "Other" with a standard control, so the page also follows Umbriel updates.

- Resolution and refresh rate are separate menus filled from the modes the display reports, plus "Highest refresh rate", "Highest resolution" and a custom entry.
- Settings the display can't use are explained, not hidden. In `umbriel color --json`, an HDR display lists `PQ` in `supported_transfer_functions`. In `umbriel outputs --json`, `adaptive_sync` is `null` on a display that can't use VRR (confirmed in Umbriel's code).
- The page shows what is active now (HDR on or off, current mode), because `auto` and `fullscreen` differ from the current state.
- SDR settings that only apply in HDR say so.

**Which config section is used.** A monitor can be configured by port (`DP-1`) or by identity (make, model, serial). If both sections match, Umbriel uses only the identity section, not a mix.

- The page edits the section Umbriel uses, and points out an ignored one.
- For a monitor with no section, it asks whether settings follow the monitor (default, when it reports an identity) or the port. **(my call)**
- Sections for monitors that aren't connected are listed and stay editable.

**Trying changes.** Unlike other pages, changes to on/off, resolution, refresh rate, scale, rotation and position are collected and tried together with an Apply button, because moving monitors one at a time creates gaps. The countdown under Display safety then applies to all of them together. `hdr` and `bit_depth` start the countdown on their own as soon as they are changed. Other settings save immediately.

Virtual outputs, display power control and saved monitor profiles are out of scope.

### Display safety

A wrong display setting can leave the screen black, so this is needed from the moment displays can be edited (stage 2). It covers on/off, `mode`, `scale`, `transform`, `position`, `hdr` and `bit_depth`.

- The change is first applied with `umbriel config set` and shown with a 15-second countdown.
- Keep writes it to the file, then clears the temporary value. Otherwise the display goes back: for rotation and resolution that no file sets, the old value is set before clearing, because they stick.
- Changes from the Displays page's Apply button are tried as one temporary value for all displays, so nothing jumps around in between, and a value Umbriel refuses stops them all. The files are written only after Keep, so even a forced restart brings the old displays back. **(the owner's choice)** Umbriel's own preview needs `--overrides` at its start, so the app can't rely on it.
- Clearing a temporary display value has the same countdown.
- Elsewhere, Reset can't be tried with a temporary value. It is saved at once, with the same countdown, and undone unless kept. **(my call)**
- Rust runs the countdown, so it finishes even if the window can't be seen or stops responding.
- If the app itself closes unexpectedly, it offers to clear leftovers at next start.
- The last enabled display can't be turned off, also not together with others. Umbriel itself allows it.

### App settings

The app's own settings are on a separate page below the sections, and are saved in `~/.config/umbriel-settings/settings.json`, outside the Umbriel config. A missing or damaged file means defaults.

- **Smooth scrolling**, off by default: sets `WEBKIT_DISABLE_DMABUF_RENDERER=1` when the app starts. Measured on a 240 Hz display: 63 frames per second without it, 241 with it, for much more CPU while scrolling. WebKit reads the variable only at start, so the page offers a restart. A variable set by the user wins and locks the switch.

### Descriptions

Labels and help text are written by hand in one file, `descriptions/en.toml`, keyed by schema path:

```toml
["appearance.border_width"]
label = "Border width"
description = "Inner border width in logical pixels"
unit = "px"

["general.xwayland"]
label = "Xwayland"
description = "Start Xwayland when an X11 app needs it"
restart = true
```

- The first draft comes from Umbriel's user docs (MIT licensed; credit them).
- A setting without an entry gets a label made from its key and the note "No description yet".
- `pnpm descriptions:check` compares the file with the installed schema and lists missing and obsolete entries. It reports without failing the build, because a new Umbriel release must not block the app.
- Layout and drop-zone settings repeated under workspaces and scratchpads may share one entry. **(my call)**

### Import and export

For moving a setup to another computer, sharing it, or keeping a copy. Part of Files & Backups (stage 4), because importing works like restoring a backup. The details below were decided in the plan for that stage.

**Export** saves one `.tar.gz` archive with the user's config files, comments included, and a manifest with their places relative to the config folder and the Umbriel version. Before saving, the app lists what goes in:

- `noctalia.toml` is left out, because Noctalia creates it.
- Files included from outside the config folder are listed, and left out unless the user adds them. They are then stored in `imported/`, and the include lines are changed to match.
- Files that settings name, such as shaders, go in when they are in the config folder and are text of up to 1 MiB. The others are only listed.
- Environment variables can hold secrets and commands can hold private paths, so the app points them out and offers to leave them out. Comments are exported as they are. If a value that was left out is still written elsewhere, the app says where.

**Import** first shows what would change, then asks. The user chooses between:

- **Replace:** the imported files take the place of the current ones. Of the current files, only those in the app's own folder are removed; the others stay on disk and are listed. This also works without a config, on a new computer.
- **Add settings:** only the chosen sections are applied, each saved where it is set now, like any other change. The imported value wins. List entries are added after the user's own, except exact copies. What can't be changed is skipped and listed.

Rules for both:

- The current files are backed up first, and one Undo takes the whole import back.
- The result is validated as a staged copy. Errors block the import, warnings don't. Settings this Umbriel version doesn't know are listed, not dropped silently.
- Display and graphics card settings (`output`, `drm`) are left out by default, because computers differ, and the current ones are kept. A wrong graphics card address could leave the screen black at the next start. If the import would change a connected display, the countdown covers all of it, and without Keep every file goes back.
- Include lines that lead nowhere are removed, because Umbriel then refuses any config with `[drm]`. Noctalia's include line is kept if there is one now. `noctalia.toml` is never written.
- Commands from the file, such as keybinds and startup programs, are shown before they are applied, because a shared config can run anything.
- An archive never writes outside the config folder: absolute paths, `..` and links are refused.

### Languages

The app is translatable from stage 1, with English as the only language for now. How it is set up is my call:

- Interface texts live in `src/locales/en.json` and are shown through `vue-i18n`. No user-visible text is written directly in components; a lint rule enforces this.
- Setting labels and help stay in `descriptions/en.toml`. A translation adds `descriptions/<language>.toml` and `src/locales/<language>.json`, with no code changes.
- Missing translations fall back to English, text by text.
- Rust sends message codes and values, such as `save.file_changed` with the file name, and the interface turns them into sentences.
- The language follows the system locale, falling back to English. A language menu is added with the second language.
- Search covers the current language and the TOML path.
- Text that comes from Umbriel (validation messages, action descriptions) and TOML names and values are shown as they are.

### Theming

The app keeps `umbriel subscribe theme` running and maps its colours to CSS variables. Card, field and track colours are blended from `background` and `text_primary`; text on accent colours is chosen for contrast; corners follow `corner_radius` within a sensible limit. Light and dark palettes both work. If the subscription ends, the app keeps the last colours and reconnects.

## Technology

The suggested stack stands, with these notes:

| Part | Choice |
|---|---|
| Desktop | Tauri 2 stable (3 is still alpha) |
| Interface | Vue 3, TypeScript, Vite, Tailwind CSS 4, shadcn-vue with Reka UI, Pinia |
| Translations | `vue-i18n` 11, with its ESLint plugin |
| Icons | `@lucide/vue`; `lucide-vue-next` is deprecated |
| Config editing | `toml_edit`, which preserves comments and formatting |
| File watching | `notify` |
| Tests | Vitest for the interface, `cargo test` for the backend |

TypeScript 7 is current; confirm that `vue-tsc` works with it during setup and otherwise pin the newest version that does.

**Division of work (my call).** Rust owns the files, the `umbriel` commands, merging, saving and backups. Vue only displays state and sends requests such as "set this path to this value". It has no file or shell access. TypeScript types are generated from the Rust ones.

Rust modules: `umbriel` (runs commands), `schema`, `config_tree` (includes, merging, origins), `editor` (TOML changes), `save` (stage, validate, write, undo), `backup`, `theme`, `watcher`.

Commands are run with argument lists, never through a shell.

## Testing

- **Merging:** small config folders covering each merge rule. Compare the app's result with a real `config dump` where possible.
- **Editing:** every edit must leave all unrelated lines identical. Include a config shaped like the author's: seven files, dotted keys, many comments, inline tables.
- **Saving:** a fake `umbriel` command simulates errors, warnings, slow replies and a stopped compositor.
- **Schema:** a saved copy plus an altered one with an unknown type and a new section; both must display.
- **Interface:** component tests for each control and custom screen.
- **Languages:** a test-only language with some texts missing proves that switching and the English fallback work. Every message code Rust can send must have an English text.
- Tests never touch the real `~/.config/umbriel`.

## Delivery

| Stage | Result |
|---|---|
| 1. Foundation | Repository, README, contributor docs, app shell, translation groundwork, live theme, schema and dump loading; all sections visible but read-only |
| 2. Saving | Plain settings editable with validation, backup, undo and reset; confirmation countdown for risky display settings; outside changes detected |
| 3. Lists and keybinds | Generic list editing, Window Rules, Keybinds, action picker |
| 4. First release | Curve editor, complete descriptions, Files & Backups screen, import and export, desktop entry, AUR package |
| 5. Displays page | Visual arrangement, resolution menus, HDR and gaming settings; released as an update |

Each stage is usable on its own and gets its own implementation plan. The first plan covers stage 1.

## Publishing

- Licence: MIT, the same as Umbriel. **(my call; the owner should confirm)**
- Repository: https://github.com/vavadik/umbriel-config-ui, default branch `main`.
- App identifier: `io.github.vavadik.UmbrielSettings`. It is disruptive to change after release. **(my call, based on the owner)**
- Releases and the AUR package are published only when the owner asks.

## Left to the builder

Component structure, icon choice, exact wording, spacing within the approved look, event names, timeouts, log format, and the slider cut-off for wide ranges.
