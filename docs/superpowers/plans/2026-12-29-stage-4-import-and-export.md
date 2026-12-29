# Stage 4: Import and Export Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Files & Backups page can save the whole Umbriel config to one file, bring such a file in on this or another computer, and restore a backup.

**Architecture:** Export, import and restore all work on sets of files in memory. One new module turns "these files should be the config" into the `FileChange` list that saving already uses, so checking on hidden copies, writing all or nothing, undo and backups stay the same. The interface always shows a preview made by Rust and then applies exactly that preview. When a connected display would change, the 15-second countdown covers the whole set of files.

**Tech Stack:** As in stage 3, plus the Rust crates `tar` and `flate2`. The file dialogs are GTK's own, as in stage 3.

**Spec:** `docs/superpowers/specs/2026-12-29-umbriel-settings-design.md`, mainly Import and export, Saving, Display safety, and Files & Backups under Sections.

## What you will be able to do afterwards

- Export your config, comments included, to one `.tar.gz` file. Before saving you see every file, environment variable and command in it, and can leave each out.
- Import such a file in two ways: replace your config with it, or add only some sections to yours. You see what would change first, and one Undo takes it all back.
- Set up a new computer: import works even when there is no config of your own yet.
- See your backups, look at what restoring one would change, and restore it. This also works while the config has errors, so it is a way out of a broken config.
- Open any config file in your text editor from the app.

**Not in this plan**, although the design lists them under stage 4: the curve editor, complete descriptions, editing the `include` list, the desktop entry and the AUR package. They don't depend on import and export, so they get a plan of their own. Also not included: importing a plain `.toml` file or an archive made by anything else.

## Decisions to confirm

The design left the details of this feature open. Task 1 updates it to match.

1. **Replace keeps this computer's displays and graphics card settings** (`output` and `drm`) unless you tick a box. `drm` was not in the design: a wrong graphics card address can leave the screen black at the next start, where no countdown can help. Kept display settings are written into the app's folder, so comments between them stay only in the backup.
2. **Restoring a backup includes the displays by default**, because it is the same computer. You can untick it.
3. **If a connected display would change, the countdown covers the whole import or restore.** Without "Keep", all files go back, not only the display settings.
4. **"Add settings" lets the imported value win.** List entries, such as window rules, are added after yours; exact copies are skipped. Something that can't be changed, such as a keybind set by Noctalia, is skipped and listed.
5. **Replace removes only the app's own files** (`umbriel-settings/`). Your other files stay on disk, even if nothing includes them any more, and the preview lists them.
6. **Noctalia's include line is kept** if your config has it now, even when the imported one doesn't. `noctalia.toml` itself is never exported, imported or restored.
7. **Errors block an import, warnings don't.** Umbriel reports settings it doesn't know as warnings, so a file from a newer version still works.
8. **A new backup is made before every import and restore**, not only the first one in each run.
9. **Comments are exported as they are.** The app can't tell whether one holds something private, so it says so. It does warn when a value you left out still appears somewhere else in the export.

## Global Constraints

- Work on the branch `stage-4-import-and-export`, cut from `stage-3-lists-and-keybinds`. Once stage 3 is merged, merge `main` into it before Task 1.
- Automated tests never touch the real `~/.config/umbriel`, the real state folder or the running compositor. Paths and the `umbriel` command are always passed in.
- Never edit `noctalia.toml`. Never write outside the config folder because of what an archive says.
- An archive is untrusted. It is read into memory once, with limits, and never unpacked to disk by the `tar` crate.
- Nothing from an archive is run, by the app or by a test.
- Nothing is written before the user has seen the preview, and what is written is what the preview showed.
- Export files and staged copies are readable only by the user (mode 0600). An export contains no user name, computer name, home folder path or file times, except in the user's own texts.
- The scroll wheel never changes a setting. Everything clickable has the hand cursor.
- Rust sends message codes and values, never sentences. Every new code gets a text in `src/locales/en.json` in the same task; `messages.test.ts` enforces it.
- Test configs are invented: no real names, home paths, commands or monitor serial numbers.
- `src/bindings/` is generated by `cargo test`. Format Rust by hand like the code around it; never run `cargo fmt` on the project.
- Each task ends with `pnpm check` passing.

## Facts to build on

Umbriel 1.1.0, 2026-12-29. **T**: tried with `umbriel config validate` or in a private Umbriel without a screen. **C**: read in this repository.

| Fact | Consequence |
|---|---|
| **T** With no user config, Umbriel uses `/usr/share/umbriel/config.toml`. When `~/.config/umbriel/config.toml` appears, it switches within 1.5 seconds, without a restart | Import works on a new computer. `can_save` is false there, so import needs its own check |
| **T** The packaged config has 79 keybinds. A user config without any leaves none | The preview warns when a config would have no keybinds |
| **T** When the `output` section disappears, scale goes back at once but rotation stays at 90° | After an import and after going back, set rotation and resolution as `settle` does |
| **T** A missing required include is a warning; a missing optional one is nothing. With `[drm]`, either is an error that stops the whole config | Remove include lines that lead nowhere |
| **T** Unknown keys, wrong types and numbers out of range are warnings. A syntax error in any file is an error | Decision 7 |
| **T** A missing shader or colour profile is a warning with the full path | New shaders must be there while the copies are checked |
| **T** Two spellings of one shortcut give "duplicate keybind" | Replace the existing spelling instead of adding a second |
| **C** `check` works with any `LoadedConfig`, also one that exists only in memory | Build the imported config as one, and check that |
| **C** `Plan::change` takes a file out of the plan before editing it, so a failed edit loses the earlier edits to that file | Try each imported setting on a copy of the plan |
| **C** `reversed` gives the files back in the opposite order | Remove files last; then undo brings them back first |
| **C** Backups contain the loaded config files by absolute path, `noctalia.toml` too | Skip that one when restoring |
| **C** `prune` keeps 20 backups and the first | Read a backup completely before making the new one, which may push it out |

Commands can be in: `keybinds.*` and `hot_corners.*.action` (actions `spawn` and `spawn-floating`, and any action with `--pipe` or `--pipe-command`), `general.autostart`, `scratchpad[].spawn_when_empty`, `events.lid_open` and `events.lid_close`. Files are named by options with `format: "path"`, except `drm.ignored_devices` and `include.*`.

## Review Focus

1. **An archive made to do harm:** `../`, absolute paths, links, a folder in the config folder that is itself a link to somewhere else, a tiny file that unpacks to gigabytes. Nothing is written, and memory stays bounded. Task 2 and Task 4.
2. **A secret that was left out but still gets exported**, because a second file sets the same variable or a comment repeats it. Task 1.
3. **A config edited between preview and Import:** nothing is overwritten; the preview is made again. Task 5.
4. **The app is killed during the countdown of an import:** the next start offers to go back, and all files return. Task 6.
5. **Restoring while the config can't even be read:** it works, and the broken files are in the new backup. Task 5.

## File Structure

```
src-tauri/src/
  archive.rs         new: reads and writes the .tar.gz, knows nothing about Umbriel
  export.rs          new: what goes in, what it mentions, leaving things out
  transfer/          new
    mod.rs           ImportOffer, ImportChoice, Preview; compares two configs
    replace.rs       a set of files becomes the config (import and restore)
    merge.rs         chosen sections are added to the config
  mentions.rs        new: finds commands, environment variables and named files
  backup.rs          also lists and reads backups
  config_tree.rs     can load a config whose files exist only in memory
  editor/values.rs   removes an include line
  session.rs         export, open, preview, apply; undo knows what it takes back
  display.rs         a trial can cover a set of files
  files.rs           also a save dialog, and opens a file in the editor
src-tauri/tests/     archive.rs, export.rs, replace.rs, merge.rs, transfer.rs; backup.rs, display.rs, live.rs grow
src/
  stores/transfer.ts                          new
  components/files/{FilesPage,BackupList,ExportDialog,ImportDialog,PreviewList,CommandList}.vue
```

`FilesPage.vue` moves from `components/settings/` to `components/files/`.

---

### Task 1: Collect what an export contains

**Files:** Create `src-tauri/src/{export,mentions}.rs`, `src-tauri/tests/export.rs`. Modify the design document (Decisions above), `src-tauri/src/lib.rs`.

**Interfaces — Consumes:** `LoadedConfig`, `Schema`, `editor::{remove_named, edit_entry, rename_includes, value_in}`. **Produces:**

```rust
// mentions.rs
pub enum MentionKind { Command, Environment }
pub struct Mention {
    pub kind: MentionKind,
    pub path: Vec<String>,          // ["environment", "TOKEN"], ["keybinds", "Mod+T"], ["scratchpad"]
    pub entry: Option<EntryPlace>,  // for a list entry: { file: String, index: u32, field: Vec<String> }
    pub text: String,               // the value, or the command
}
pub fn mentions(config: &LoadedConfig, schema: &Schema) -> Vec<Mention>
/// Files named by settings: (file that says it, path as resolved).
pub fn named_files(config: &LoadedConfig, schema: &Schema) -> Vec<(PathBuf, PathBuf)>

// export.rs
pub struct ExportFile { pub path: String, pub name: String, pub kind: ExportFileKind, pub included: bool }
pub enum ExportFileKind { Config, Outside, Named, Unusable }
pub struct ExportOffer { pub files: Vec<ExportFile>, pub mentions: Vec<Mention> }
pub struct ExportChoice { pub outside: Vec<String>, pub leave_out: Vec<u32> }  // paths; positions in `mentions`
pub struct ExportContent { pub files: BTreeMap<String, String>, pub still_there: Vec<StillThere> }
pub struct StillThere { pub file: String, pub line: u32 }
pub fn offer(config: &LoadedConfig, schema: &Schema) -> ExportOffer
pub fn collect(config: &LoadedConfig, schema: &Schema, choice: &ExportChoice) -> Result<ExportContent, AppMessage>
```

`files` in `ExportContent` maps a relative name to its text. The main file is always `config.toml`.

- [ ] **Step 1: Write the failing tests** on a temporary config folder.

| Test | Asserts |
|---|---|
| `files_are_exported_byte_for_byte` | seven files with comments, nothing left out → same texts, names relative to the config folder |
| `noctalia_is_never_exported` | not in the offer; its include line stays in `config.toml` |
| `outside_files_need_a_choice` | `~/shared/rules.toml` is `Outside`, `included: false`. Chosen: exported as `imported/rules.toml`, and the include line says so. Two with one name become `rules.toml` and `rules-2.toml` |
| `an_outside_file_keeps_its_own_includes` | its relative include still leads to the right file after the move |
| `named_files_inside_the_folder_are_exported` | `shaders/glow.frag` is `Named` and included. One outside the folder, a binary one or one over 1 MiB is `Unusable` and only listed |
| `every_command_is_found` | one of each place in "Facts to build on", plus an action `screenshot --pipe x`; `window-close` isn't one |
| `a_left_out_value_is_gone_from_every_file` | `environment.TOKEN` set in two files → in neither text; other lines unchanged |
| `a_left_out_command_is_gone` | keybind: the whole keybind; autostart: the whole setting; scratchpad: only `spawn_when_empty` |
| `a_value_that_is_still_there_is_reported` | the value of `TOKEN` also in a comment → file and line in `still_there`. Values shorter than 4 characters aren't searched for |

- [ ] **Step 2:** Run `cd src-tauri && cargo test --test export`. Expected: compile errors for the missing modules.
- [ ] **Step 3: Implement.** `mentions` reads values from the files, not the dump, so nothing hidden by a later file is missed. An editor error while leaving something out becomes the new code `export_cannot_leave_out { path, file }`; the export stops.
- [ ] **Step 4:** Run it again. Expected: 9 passed.
- [ ] **Step 5:** Update the design. `pnpm check`, commit "Collect what an export contains".

---

### Task 2: Write and read the archive

**Files:** Create `src-tauri/src/archive.rs`, `src-tauri/tests/archive.rs`. Modify `Cargo.toml` (`tar = "0.4"`, `flate2 = "1"`), `message.rs`, `en.json`.

**Interfaces — Produces:**

```rust
pub struct Manifest {
    pub format: u32,               // 1
    pub app_version: String,
    pub umbriel_version: String,   // from `umbriel --version`, first line
    pub created: String,           // same form as in backups
    pub left_out: Vec<String>,     // dotted paths, never values
}
pub struct Archive { pub manifest: Manifest, pub files: BTreeMap<String, String> }
pub fn write(path: &Path, archive: &Archive) -> Result<(), AppMessage>
pub fn read(path: &Path) -> Result<Archive, AppMessage>
```

Layout: `manifest.json` first, then `files/<relative name>`. Limits: 200 files, 1 MiB each, 16 MiB unpacked in total, counted on the unpacked stream (`Read::take`), not from the sizes the headers claim.

New codes: `import_not_an_export { file }`, `import_newer { version }`, `import_unsafe { name }`, `import_too_big { file }`, `export_failed { file, detail }`.

- [ ] **Step 1: Write the failing tests.** Bad archives are built in the test with `tar::Builder`; names the builder refuses are written into the raw header.

| Test | Asserts |
|---|---|
| `what_goes_in_comes_out` | same files and manifest, also with a 150-character name and non-ASCII text |
| `the_archive_says_nothing_about_its_owner` | owner ids 0, no names, time 0; file mode of the archive 0600 |
| `a_failed_export_leaves_the_old_file` | target folder not writable → `export_failed`; an existing file is unchanged and no temporary file is left |
| `unsafe_names_are_refused` | `files/../x`, `/etc/x`, `files/a/../../x`, a name with a NUL or a backslash, the same name twice, and `files/noctalia.toml` → `import_unsafe` |
| `only_plain_files_are_accepted` | symbolic link, hard link, device, FIFO → `import_unsafe` |
| `too_much_is_refused_early` | 201 files; one file of 1 MiB + 1 byte; 1 GiB of zeros packed small → `import_too_big`, in under a second |
| `other_files_are_not_exports` | a PNG, a cut-off archive, a `.tar.gz` without manifest or without `files/config.toml`, text that isn't UTF-8 → `import_not_an_export` |
| `a_newer_format_is_refused` | `format: 2` → `import_newer`; unknown fields in format 1 are ignored |

- [ ] **Step 2:** Run `cargo test --test archive`. Expected: compile errors.
- [ ] **Step 3: Implement.** Iterate over `Archive::entries` and read into memory; never call `unpack`. Allow only `EntryType::Regular` (the crate handles long names itself). Write to a hidden sibling and rename it, reusing the way `save::replace` does it.
- [ ] **Step 4:** Run it again. Expected: 8 passed.
- [ ] **Step 5:** `pnpm check`, commit "Write and read export files".

---

### Task 3: Load a config from memory and compare two

**Files:** Create `src-tauri/src/transfer/mod.rs`. Modify `src-tauri/src/{config_tree,backup}.rs`, `src-tauri/src/editor/values.rs`, their tests.

**Interfaces — Produces:**

```rust
// config_tree.rs: what a file is, instead of what is on disk
pub enum Text<'a> { Is(&'a str), Missing }
pub fn load_config_with(root: &Path, env: …, replaced: &BTreeMap<&Path, Text>) -> Result<LoadedConfig, AppMessage>

// editor
pub fn remove_include(text: &str, raw: &str) -> Result<String, EditError>

// backup.rs
pub struct BackupInfo { pub id: String, pub created: String, pub is_first: bool, pub files: Vec<String> }
pub fn list(folder: &Path) -> Vec<BackupInfo>           // newest first
pub fn read(folder: &Path, id: &str) -> Result<BTreeMap<PathBuf, String>, AppMessage>

// transfer/mod.rs
pub struct Difference { pub path: Vec<String>, pub before: Option<Json>, pub after: Option<Json> }
pub struct ListDifference { pub list: Vec<String>, pub added: Vec<Json>, pub removed: Vec<Json> }
/// Values as the files say them, by path.
pub fn values_of(config: &LoadedConfig) -> BTreeMap<Vec<String>, Json>
pub fn differences(before: Option<&LoadedConfig>, after: &LoadedConfig) -> (Vec<Difference>, Vec<ListDifference>)
```

New code: `backup_unreadable { id }`.

- [ ] **Step 1: Write the failing tests.**
  - A file that is `Missing` in memory but exists on disk isn't read, and its include counts as missing.
  - `remove_include` takes one entry out of a one-line and a multi-line array, in `include.files` and `include.optional.files`, with its own comment and nothing else.
  - `backup::list` is sorted, marks the oldest as the first, and skips a folder without a readable manifest. `read` with an id that isn't in the list, such as `../x`, gives `backup_unreadable`. A manifest written by stage 2 is read; copy one into the test with invented paths.
  - `differences` treats `1` and `1.0` as equal (`same_value`), reports a moved setting as no difference, and counts two equal rules as two.
- [ ] **Step 2:** Run `cargo test --test config_tree --test editor --test backup`. Expected: fail.
- [ ] **Step 3: Implement.** Existing callers of `load_config_with` pass `Text::Is`.
- [ ] **Step 4:** Run them again. Expected: pass.
- [ ] **Step 5:** `pnpm check`, commit "Compare configs before applying them".

---

### Task 4: Plan an import or a restore

**Files:** Create `src-tauri/src/transfer/{replace,merge}.rs`, `src-tauri/tests/{replace,merge}.rs`, `src-tauri/tests/fixtures/chords.json`. Modify `save/{mod,values}.rs` (`Plan` derives `Clone`; `Plan::new` for a config in memory), `src/lib/chord.test.ts`.

**Interfaces — Produces:**

```rust
/// Files that should become the config, by their full path.
pub struct NewConfig { pub root: PathBuf, pub files: BTreeMap<PathBuf, String>, pub keep_displays: bool }
pub struct Planned {
    pub changes: Vec<FileChange>,       // in write order; removed files last
    pub after: LoadedConfig,            // as it will be
    pub unused: Vec<String>,            // the user's files that nothing includes any more
    pub skipped: Vec<Skipped>,
}
pub struct Skipped { pub path: Vec<String>, pub reason: AppMessage }

pub fn plan_replace(now: Option<&LoadedConfig>, new: NewConfig, schema: &Schema, env: …) -> Result<Planned, AppMessage>
/// `sections` are top-level keys, such as "appearance".
pub fn plan_merge(now: &LoadedConfig, imported: &LoadedConfig, sections: &[String], schema: &Schema, env: …) -> Result<Planned, AppMessage>
```

- [ ] **Step 1: Write the failing tests for replacing.**

| Test | Asserts |
|---|---|
| `every_file_gets_the_new_text` | included files first, `config.toml` last, then removed ones |
| `only_the_apps_own_files_are_removed` | an old `umbriel-settings/layout.toml` is removed; an old `general.toml` stays and is in `unused` |
| `displays_and_graphics_card_are_kept` | imported `output` and `drm` gone, today's values present, `drm` in `config.toml`; settings of the same monitor aren't mixed |
| `displays_are_replaced_when_asked` | `keep_displays: false` → the imported sections, untouched |
| `without_a_config_nothing_is_kept` | `now: None` → the imported files without `output` and `drm` |
| `includes_that_lead_nowhere_are_removed` | also with `[drm]`; an optional `noctalia.toml` may stay unless there is `[drm]` |
| `noctalia_stays_included` | included today, not in the import → line added last; `noctalia.toml` never in `changes` |
| `a_link_can_not_lead_outside` | `config/shaders` is a link to another folder, the import has `shaders/a.frag` → `import_unsafe`. A `config.toml` that is itself a link and is loaded today stays a link and is written through. A backup may restore files outside the config folder, because the app made it from files that were loaded |
| `files_nobody_uses_are_not_written` | an archive with `notes.txt` that nothing includes or names → not in `changes`, listed in `skipped` |
| `a_read_only_file_stops_it` | `save_read_only` |

- [ ] **Step 2: Write the failing tests for adding.**

| Test | Asserts |
|---|---|
| `a_setting_is_saved_where_it_is_set` | set in `general.toml` → changed there, comment kept; unset → app folder |
| `only_chosen_sections_change` | the rest of the import has no effect |
| `rules_are_added_after_mine_once` | new ones in the app's folder in the imported order, equal ones skipped |
| `a_name_is_replaced_as_a_whole` | an effect preset with other fields and passes → no old field is left |
| `scratchpads_and_workspaces_have_no_twins` | same `name` or `index` → the existing entry is replaced, because Umbriel rejects two |
| `another_spelling_is_the_same_shortcut` | mine `Ctrl+B`, imported `Control+B` → the value of `Ctrl+B` changes |
| `what_can_not_change_is_skipped_and_the_rest_is_saved` | a Noctalia keybind and an unknown setting between two good ones in the same file → both good ones are planned |

- [ ] **Step 3:** Run `cargo test --test replace --test merge`. Expected: compile errors.
- [ ] **Step 4: Implement.**
  - Replacing: load the new files with `Text`, today's other files as `Missing` unless they are outside the config folder or `noctalia.toml`. Remove `output` and `drm` with `remove_named`, then set today's values with `Plan` on that in-memory config. Compute `changes` against what is on disk now, so it also works when today's config can't be read.
  - Adding: one `Plan`, cloned before each setting; a failed setting restores the clone and goes to `skipped`. The existing guard against old settings (`read_planned`) runs with "is in a chosen section" as its test.
  - Shortcuts: a small `same_chord` in Rust. `chords.json` lists pairs and whether they are equal; both `chord.test.ts` and a Rust test read it, so the two can't drift apart.
- [ ] **Step 5:** Run them again. Expected: 17 passed, and `pnpm vitest run src/lib/chord.test.ts` passes.
- [ ] **Step 6:** `pnpm check`, commit "Plan imports and restores".

---

### Task 5: Preview, apply and undo

**Files:** Create `src-tauri/tests/transfer.rs`. Modify `src-tauri/src/{session,save/mod,state,lib,files,message}.rs`, `src/lib/ipc.ts`, `en.json`.

**Interfaces — Produces:**

```rust
pub enum Source { File { path: String }, Backup { id: String } }
pub struct ImportOffer { pub id: u32, pub manifest: Option<Manifest>, pub sections: Vec<String>, pub can_add: bool }
pub enum ImportChoice { Replace { displays: bool }, Add { sections: Vec<String> } }
pub struct Preview {
    pub id: u32,
    pub files: Vec<PreviewFile>,            // { path, kind: Created | Changed | Removed | Unused }
    pub values: Vec<Difference>,
    pub lists: Vec<ListDifference>,
    pub commands: Vec<Mention>,             // only those that aren't in the config today
    pub skipped: Vec<Skipped>,
    pub warnings: Vec<Diagnostic>,
    pub errors: Vec<Diagnostic>,            // not empty: can't be applied
    pub no_keybinds: bool,
    pub needs_trial: bool,
}
pub enum UndoLabel { Settings(Vec<Vec<String>>), Import, Restore }   // ConfigState.undo: Option<UndoLabel>

impl Session {
    pub async fn export_offer(&self) -> Result<ExportOffer, AppMessage>
    pub async fn export(&self, choice: ExportChoice, target: PathBuf) -> Result<Vec<StillThere>, AppMessage>
    pub async fn backups(&self) -> Vec<BackupInfo>
    pub async fn open_source(&self, source: Source) -> Result<ImportOffer, AppMessage>
    pub async fn preview(&self, offer: u32, choice: ImportChoice) -> Result<Preview, AppMessage>
    pub async fn apply(self: &Arc<Self>, preview: u32) -> Result<TrialStart, AppMessage>
}
```

`Inner` keeps the opened files and the last plan, so a file swapped on disk after opening changes nothing. Tauri commands have the same names. `choose_export_target(title, name)` shows a save dialog that asks before overwriting; `open_file(path)` opens a file from the current tree, and no other, in the user's editor.

New codes: `import_changed` (the config changed since the preview), `import_over` (an old id), `import_has_errors`, `open_failed { file }`.

- [ ] **Step 1: Write the failing tests** with the fake `umbriel`.

| Test | Asserts |
|---|---|
| `a_preview_changes_nothing` | no file, no backup, no staged copy left |
| `import_then_undo_gives_every_byte_back` | also removed and created files; `undo` is `Import` in between |
| `every_import_makes_a_backup` | two imports → two more backups, each with the state before it |
| `overwritten_files_are_backed_up_too` | an existing file that wasn't included until now is in the backup |
| `restoring_the_oldest_of_21_works` | the new backup may remove it, but it was read before |
| `a_change_after_the_preview_stops_it` | edit a file, then apply → `import_changed`, nothing written; a new preview works |
| `errors_block_and_warnings_do_not` | `errors` → `apply` gives `import_has_errors` |
| `a_config_that_can_not_be_read_can_be_restored` | broken `config.toml` → the preview works, the restore works, the broken text is in the new backup |
| `import_works_without_a_user_config` | `Replace` creates `config.toml`; `can_add` is false |
| `a_new_shader_is_there_while_checking` | the fake sees it; afterwards it is gone unless applied |
| `new_commands_are_listed` | a changed command is new, an equal one isn't |
| `no_keybinds_is_noticed` | today some, afterwards none |
| `nothing_runs_during_a_trial` | `trial_running` for preview, apply and export |

- [ ] **Step 2:** Run `cargo test --test transfer`. Expected: compile errors.
- [ ] **Step 3: Implement.**
  - `apply` compares every file in `changes` with its `before`, and the loaded files with `changed_file`, immediately before writing.
  - Staging: TOML files as today, as hidden siblings. Other files that don't exist yet are created under their real names with `create_new` and removed afterwards, because Umbriel looks for exactly that name. `Staged` also removes nested new folders, innermost first.
  - After writing, wait with `confirm` until the changed values are used, for at most 5 seconds.
  - `needs_trial` is true when `used_by` differs for a connected display. Until Task 6, `apply` then refuses with `save_needs_trial`.
  - If an import would turn off every connected display, the preview fails with `last_display`.
- [ ] **Step 4:** Run it again. Expected: 13 passed.
- [ ] **Step 5:** `pnpm check`, commit "Preview, apply and undo imports".

---

### Task 6: Countdown for a set of files

**Files:** Modify `src-tauri/src/display.rs`, `src-tauri/tests/display.rs`, `src/stores/config.ts`, `src/components/layout/{TrialDialog,SaveNotice}.vue`, `en.json`.

**Interfaces — Produces:** `Kind::Files(TriedFiles)` and `Note::Files(TriedFiles)`; `Trial.path` becomes `Trial.subject: TrialSubject` with `Setting(Vec<String>)`, `Import` and `Restore`; `leftover_trial` returns the subject.

```rust
struct TriedFiles {
    files: Vec<FileChange>,                 // what was written
    live: Vec<(Vec<String>, String)>,       // rotation and resolution before, as TOML
    risky: Vec<(Vec<String>, Json)>,        // all display settings that differ, with their old values
}
```

- [ ] **Step 1: Write the failing tests.**

| Test | Asserts |
|---|---|
| `an_import_goes_back_when_nobody_answers` | all files as before, `TimedOut`, no undo step left |
| `a_kept_import_can_be_undone` | one undo step, and it also sets the old rotation again |
| `rotation_returns_to_normal_when_the_import_has_none` | default set and cleared, as for Reset |
| `a_killed_app_offers_to_go_back` | a new session finds the note, `clear_leftover` restores every file |
| `a_file_edited_during_the_countdown_is_not_overwritten` | `Failed`; no file changes; the old display settings are set for now with `set_override`; the note stays |
| `an_import_without_display_changes_has_no_countdown` | `TrialStart::Saved` |
| `old_notes_still_work` | a `trial.json` written by stage 3 is read |

- [ ] **Step 2:** Run `cargo test --test display`. Expected: the new ones fail.
- [ ] **Step 3: Implement.** Write the note before the files. Set and clear one display setting at a time through `settle`.
- [ ] **Step 4:** Interface: the dialog's text depends on the subject ("Keep the imported settings?"). `config.trial.setting` becomes optional, and nothing marks a row as pending for an import. Test with `App` that all three endings leave no row pending.
- [ ] **Step 5:** `pnpm check`, commit "Count down imports that change a display".

---

### Task 7: The Files & Backups page and the export dialog

**Files:** Create `src/components/files/{FilesPage,BackupList,ExportDialog,CommandList}.vue`, `src/stores/transfer.ts`, `src/files.test.ts`, `src/components/ui/{dialog,checkbox}` from shadcn-vue. Modify `SectionPage.vue`, `AppHeader.vue`, `en.json`.

**Page, top to bottom:** Export and Import buttons with one line of help each; the files in load order, each with "Open"; the backups, newest first, with date, number of files, "First" on the oldest, and "Restore".

**Export dialog:** the files with a checkbox where there is a choice; then "Environment variables" and "Commands", each entry with its value and a checkbox, all ticked. "Leave out all" above each group. A note: "Comments are exported as they are." The button says "Save as…". The suggested name is `umbriel-config-<date>.tar.gz`.

- [ ] **Step 1: Write the failing tests** with `mockIPC`.
  - Values of environment variables are hidden behind "Show" until clicked, so they aren't visible in a screen share.
  - Unticked entries arrive as `leave_out`; a cancelled save dialog keeps the export dialog open with its choices.
  - `still_there` keeps the dialog open and names file and line: "A value you left out is still in general.toml, line 12." The export exists by then, so the text says so, and the choices can be changed for another one.
  - With no environment variables or commands, those groups aren't shown.
  - Export is off while the config can't be read or isn't the user's own; Import and Restore are on.
  - Dates follow the system's language and time zone.
  - The page stays usable when `config.state.tree` is null: backups and Import are there.
  - All lists work with the keyboard alone, and focus returns to the button that opened a dialog.
- [ ] **Step 2:** Run `pnpm vitest run src/files.test.ts`. Expected: fail.
- [ ] **Step 3: Implement.** Everything goes through the queue in `config.ts` (`enqueue`), so an export never catches a half-finished save.
- [ ] **Step 4:** Run it again. Expected: pass. Add both new controls to `wheel.test.ts`.
- [ ] **Step 5:** `pnpm check`, commit "Add export and the list of backups".

---

### Task 8: The import dialog

**Files:** Create `src/components/files/{ImportDialog,PreviewList}.vue`, `src/import.test.ts`. Modify `stores/{transfer,config}.ts`, `SaveNotice.vue`, `en.json`.

**Steps in the dialog:**

1. **Choose.** Where the file is from (Umbriel version, date, what was left out). "Replace my config" or "Add settings to mine". Replace has a checkbox "Also use its display and graphics card settings". Add has a checkbox for each section in the file; Displays and Advanced start unticked. A restore skips this step and has the display checkbox in step 2, ticked.
2. **Check.** Commands first, in full, under "These commands can run on your computer". Then what changes, grouped by section with readable names, old and new value; rules as their one-line summary; then files, skipped settings and warnings, collapsed. The button says "Replace", "Add" or "Restore".

- [ ] **Step 1: Write the failing tests.**
  - Changing a choice asks for a new preview. An answer to an older question is ignored.
  - The button is off while there is no preview or it has errors; the errors name file and line.
  - Commands are always visible, never collapsed, and shown as plain text, so markup in them does nothing.
  - Values of environment variables are hidden behind "Show", as in the export dialog.
  - `no_keybinds` shows "You would have no keyboard shortcuts."
  - `needs_trial` announces the countdown before the click.
  - `import_changed` makes a new preview and says why; it doesn't apply by itself.
  - Nothing to change: "Your config already matches this file", without a button.
  - After applying, the notice says "Imported" with Undo. Undo in the header and Ctrl+Z work. Old errors on rows are gone. Drafts stay.
  - 500 changes open without a visible delay: groups with more than 20 start collapsed.
- [ ] **Step 2:** Run `pnpm vitest run src/import.test.ts`. Expected: fail.
- [ ] **Step 3: Implement.** Labels come from `labelOf`, summaries from `lib/summary.ts`.
- [ ] **Step 4:** Run it again. Expected: pass.
- [ ] **Step 5:** `pnpm check`, commit "Add import and restore".

---

### Task 9: Prove it against the real Umbriel

**Files:** Modify `src-tauri/tests/live.rs`, `README.md`, `CONTRIBUTING.md`; add `docs/images/import.png`.

- [ ] **Step 1: Extend `live.rs`**, still `#[ignore]` and in a private Umbriel.

| Test | Asserts |
|---|---|
| `an_export_works_on_another_computer` | export in one Umbriel, import in a second without a config → the dumps agree apart from `output` and `drm` |
| `replace_and_undo_are_used_by_umbriel` | the dump follows both |
| `added_settings_are_used_by_umbriel` | settings, a rule, a keybind and a preset with a shader → used, no new warnings |
| `an_import_that_rotates_the_display_goes_back` | the rotation of `HEADLESS-1` after the time is up |
| `a_broken_config_can_be_restored` | syntax error in `config.toml` → restore → no diagnostics |

- [ ] **Step 2:** Run `pnpm test:umbriel`. Expected: 21 passed. `systemctl --user show-environment` prints the same before and after.
- [ ] **Step 3: Try the app itself** in the private Umbriel: export with one variable left out, look into the file with `tar tzvf`, import it both ways, undo, restore the first backup. Take the screenshot with invented data and look at it.
- [ ] **Step 4: Ask the owner to try it on their own config:** export and check the list of commands and variables; import the same file and see "already matches"; restore the newest backup and undo. Compare the config with `~/umbriel-config-backup-2026-12-29` afterwards.
- [ ] **Step 5:** README: moving a setup to another computer, and what an export can reveal. CONTRIBUTING: the archive format and when to raise its number.
- [ ] **Step 6:** `pnpm check` and `pnpm test:umbriel`, commit "Test import and export against Umbriel".

---

## After the last task

- Run the whole-branch review with the Review Focus list above.
- Confirm that the owner's config differs from the backup only by changes they made themselves.
- Push the branch and give the pull request link. Merging is the owner's decision.
