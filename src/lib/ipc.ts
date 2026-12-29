import type { ConfigState } from '@/bindings/ConfigState'
import type { Theme } from '@/bindings/Theme'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

export const ipc = {
  /** Rejects with an `AppMessage`. */
  loadConfig: () => invoke<ConfigState>('load_config'),
  currentTheme: () => invoke<Theme | null>('current_theme'),
  onThemeChanged: (callback: (theme: Theme) => void) =>
    listen<Theme>('theme-changed', (event) => callback(event.payload)),
}
