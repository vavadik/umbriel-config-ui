import type { OpenWindow } from '@/bindings/OpenWindow'

let count = 0

/** An invented window. */
export function makeWindow(window: Partial<OpenWindow> = {}): OpenWindow {
  return {
    id: String(++count), app_id: null, title: null, xdg_tag: null, output: null, content_type: 'none', dialog: false,
    focused: false, floating: false, fullscreen: false, maximized: false, maximized_to_edges: false, pinned: false,
    scratchpad: false, ...window,
  }
}
