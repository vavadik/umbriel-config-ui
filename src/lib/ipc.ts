import type { AppMessage } from '@/bindings/AppMessage'
import type { BackupInfo } from '@/bindings/BackupInfo'
import type { Change } from '@/bindings/Change'
import type { ConfigState } from '@/bindings/ConfigState'
import type { Display } from '@/bindings/Display'
import type { DisplayTrial } from '@/bindings/DisplayTrial'
import type { ExportChoice } from '@/bindings/ExportChoice'
import type { ExportOffer } from '@/bindings/ExportOffer'
import type { ImportChoice } from '@/bindings/ImportChoice'
import type { IncludeChange } from '@/bindings/IncludeChange'
import type { ImportOffer } from '@/bindings/ImportOffer'
import type { Preview } from '@/bindings/Preview'
import type { Source } from '@/bindings/Source'
import type { StillThere } from '@/bindings/StillThere'
import type { ActionInfo } from '@/bindings/ActionInfo'
import type { OpenWindow } from '@/bindings/OpenWindow'
import type { Request } from '@/bindings/Request'
import type { SaveResult } from '@/bindings/SaveResult'
import type { SmoothScrolling } from '@/bindings/SmoothScrolling'
import type { Theme } from '@/bindings/Theme'
import type { TrialEnded } from '@/bindings/TrialEnded'
import type { TrialSubject } from '@/bindings/TrialSubject'
import type { TrialStart } from '@/bindings/TrialStart'
import { getVersion } from '@tauri-apps/api/app'
import { invoke } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { listen } from '@tauri-apps/api/event'

export const ipc = {
  appVersion: getVersion,
  /** Rejects with an `AppMessage`. */
  loadConfig: () => invoke<ConfigState>('load_config'),
  /** Rejects with an `AppMessage`, and then no file was changed. */
  save: (request: Request) => invoke<SaveResult>('save_changes', { request }),
  undoSave: () => invoke<TrialStart>('undo_save'),
  /** Copies Umbriel's packaged config when the user has none. */
  createConfig: () => invoke<ConfigState>('create_config'),
  /** Tells about a trial when the display could end up unusable. Rejects with an `AppMessage`. */
  clearOverride: (path: string[]) => invoke<TrialStart>('clear_override', { path }),
  /** Tries a display setting. Without `keepTrial`, Rust goes back when the time is up. */
  startTrial: (change: Change) => invoke<TrialStart>('start_trial', { change }),
  tryDisplays: (trial: DisplayTrial) => invoke<TrialStart>('try_displays', { trial }),
  keepTrial: (id: number) => invoke<SaveResult>('keep_trial', { id }),
  revertTrial: (id: number) => invoke<ConfigState>('revert_trial', { id }),
  onTrialEnded: (callback: (ended: TrialEnded) => void) =>
    listen<TrialEnded>('trial-ended', (event) => callback(event.payload)),
  /** What a killed app was still trying. */
  leftoverTrial: () => invoke<TrialSubject | null>('leftover_trial'),
  clearLeftover: () => invoke<ConfigState>('clear_leftover'),
  /** Leaves the setting as it is, and doesn't ask again. */
  forgetLeftover: () => invoke<void>('forget_leftover'),
  /** The connected displays. */
  listDisplays: () => invoke<Display[]>('list_displays'),
  /** Shows on each display which one it is, for three seconds. Rejects with an `AppMessage`. */
  identifyDisplays: () => invoke<void>('identify_displays'),
  listActions: () => invoke<ActionInfo[]>('list_actions'),
  /** The last word may be empty. */
  suggestArguments: (words: string[]) => invoke<string[]>('suggest_arguments', { words }),
  /** Takes the keyboard until a shortcut is pressed. Rejects with an `AppMessage`. */
  startRecording: () => invoke<void>('start_recording'),
  stopRecording: () => invoke<void>('stop_recording'),
  onRecordingStep: (callback: (held: string[]) => void) =>
    listen<string[]>('recording-step', (event) => callback(event.payload)),
  /** Null when it ended without a shortcut. */
  onRecordingEnded: (callback: (chord: string | null) => void) =>
    listen<string | null>('recording-ended', (event) => callback(event.payload)),
  listWindows: () => invoke<OpenWindow[]>('list_windows'),
  /** Null when the user cancels. */
  chooseFile: (title: string, current: string | null) => invoke<string | null>('choose_file', { title, current }),
  /** Null when the user cancels. The dialog asks before it replaces a file. */
  chooseExportTarget: (title: string, name: string) =>
    invoke<string | null>('choose_export_target', { title, name }),
  /** Only opens files of the config. Rejects with an `AppMessage`. */
  openFile: (path: string) => invoke<void>('open_file', { path }),
  exportOffer: () => invoke<ExportOffer>('export_offer'),
  /** Writes what the last offer showed. */
  exportConfig: (choice: ExportChoice, target: string) =>
    invoke<StillThere[]>('export_config', { choice, target }),
  listBackups: () => invoke<BackupInfo[]>('list_backups'),
  openSource: (source: Source) => invoke<ImportOffer>('open_source', { source }),
  /** Changes nothing. */
  previewImport: (offer: number, choice: ImportChoice) => invoke<Preview>('preview_import', { offer, choice }),
  /** Changes nothing. `applyImport` applies it. */
  previewIncludes: (change: IncludeChange) => invoke<Preview>('preview_includes', { change }),
  applyImport: (preview: number) => invoke<TrialStart>('apply_import', { preview }),
  currentTheme: () => invoke<Theme | null>('current_theme'),
  onThemeChanged: (callback: (theme: Theme) => void) =>
    listen<Theme>('theme-changed', (event) => callback(event.payload)),
  /** Someone else changed a config file. */
  onConfigChanged: (callback: () => void) => listen('config-changed', callback),
  /** A display was plugged in, turned off, moved or changed in another way. */
  onDisplaysChanged: (callback: () => void) => listen('displays-changed', callback),
  smoothScrolling: () => invoke<SmoothScrolling>('smooth_scrolling'),
  /** Takes effect after a restart. Rejects with an `AppMessage`. */
  setSmoothScrolling: (on: boolean) => invoke<SmoothScrolling>('set_smooth_scrolling', { on }),
  /** Runs before the window closes, which waits for it. `keepOpen` stops that. */
  onClose: (callback: (keepOpen: () => void) => void | Promise<void>) =>
    getCurrentWindow().onCloseRequested((event) => callback(() => event.preventDefault())),
  /** Closes the window without asking. */
  closeWindow: () => getCurrentWindow().destroy(),
  restart: () => invoke<void>('restart'),
}

/** An `AppMessage`, or a failure that didn't come from the app's own code. */
export type Failure = AppMessage | { code: 'unexpected'; params: { detail: string } }

export function toFailure(reason: unknown): Failure {
  const isAppMessage = typeof reason === 'object' && reason !== null && 'code' in reason
  return isAppMessage ? (reason as AppMessage) : { code: 'unexpected', params: { detail: String(reason) } }
}
