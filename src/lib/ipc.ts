import type { AppMessage } from '@/bindings/AppMessage'
import type { Change } from '@/bindings/Change'
import type { ConfigState } from '@/bindings/ConfigState'
import type { SaveResult } from '@/bindings/SaveResult'
import type { SmoothScrolling } from '@/bindings/SmoothScrolling'
import type { Theme } from '@/bindings/Theme'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

export const ipc = {
  /** Rejects with an `AppMessage`. */
  loadConfig: () => invoke<ConfigState>('load_config'),
  /** Rejects with an `AppMessage`, and then no file was changed. */
  saveChanges: (changes: Change[]) => invoke<SaveResult>('save_changes', { changes }),
  undoSave: () => invoke<SaveResult>('undo_save'),
  /** Copies Umbriel's packaged config when the user has none. */
  createConfig: () => invoke<ConfigState>('create_config'),
  clearOverride: (path: string[]) => invoke<ConfigState>('clear_override', { path }),
  currentTheme: () => invoke<Theme | null>('current_theme'),
  onThemeChanged: (callback: (theme: Theme) => void) =>
    listen<Theme>('theme-changed', (event) => callback(event.payload)),
  /** Someone else changed a config file. */
  onConfigChanged: (callback: () => void) => listen('config-changed', callback),
  smoothScrolling: () => invoke<SmoothScrolling>('smooth_scrolling'),
  /** Takes effect after a restart. Rejects with an `AppMessage`. */
  setSmoothScrolling: (on: boolean) => invoke<SmoothScrolling>('set_smooth_scrolling', { on }),
  restart: () => invoke<void>('restart'),
}

/** An `AppMessage`, or a failure that didn't come from the app's own code. */
export type Failure = AppMessage | { code: 'unexpected'; params: { detail: string } }

export function toFailure(reason: unknown): Failure {
  const isAppMessage = typeof reason === 'object' && reason !== null && 'code' in reason
  return isAppMessage ? (reason as AppMessage) : { code: 'unexpected', params: { detail: String(reason) } }
}
