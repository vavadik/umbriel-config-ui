import type { Display } from '@/bindings/Display'
import type { OpenWindow } from '@/bindings/OpenWindow'

export interface Count {
  windows: number
  /** False when a condition can't be checked from outside, so fewer windows may match. */
  exact: boolean
}

type Conditions = Record<string, unknown>

const PATTERNS = ['app_id', 'title', 'xdg_tag', 'output']
const STATES: Record<string, (window: OpenWindow) => boolean> = {
  is_dialog: (window) => window.dialog,
  is_floating: (window) => window.floating,
  is_focused: (window) => window.focused,
  is_fullscreen: (window) => window.fullscreen,
  is_maximized: (window) => window.maximized || window.maximized_to_edges,
  is_maximized_to_edges: (window) => window.maximized_to_edges,
  is_pinned: (window) => window.pinned,
  is_scratchpad: (window) => window.scratchpad,
}

const listOf = (value: unknown): unknown[] => (Array.isArray(value) ? value : [value])

/** An empty list, and a pattern that every value contains, let everything through. */
function isOpen(value: unknown): boolean {
  if (value === null || value === undefined) return true
  if (Array.isArray(value)) return value.length === 0 || value.includes('')
  return value === ''
}

function limiting(match: unknown): [string, unknown][] {
  return Object.entries(Object(match) as Conditions).filter(([, value]) => !isOpen(value))
}

/** Whether a rule is limited to something at all. */
export function hasConditions(rule: unknown): boolean {
  return limiting(Object(rule).match).length > 0
}

/** Umbriel's patterns are close enough to JavaScript's. It has the last word when saving. */
export function isPattern(text: string): boolean {
  try {
    new RegExp(text)
    return true
  } catch {
    return false
  }
}

/** How many of the open windows a rule applies to. Null for a pattern that isn't valid. */
export function countMatches(match: unknown, windows: OpenWindow[], displays: Display[]): Count | null {
  const conditions = limiting(match)
  const patterns = conditions.filter(([key]) => PATTERNS.includes(key))
  if (!patterns.flatMap(([, value]) => listOf(value)).every((text) => isPattern(String(text)))) return null

  const tests = conditions.flatMap(([key, value]) => {
    if (PATTERNS.includes(key)) {
      const expressions = listOf(value).map((text) => new RegExp(String(text)))
      return [(window: OpenWindow) => textsOf(window, key, displays).some((text) => expressions.some((one) => one.test(text)))]
    }
    if (key === 'content_type') return [(window: OpenWindow) => window.content_type === value]
    const state = STATES[key]
    return state ? [(window: OpenWindow) => state(window) === value] : []
  })
  return {
    windows: windows.filter((window) => tests.every((test) => test(window))).length,
    exact: tests.length === conditions.length,
  }
}

function textsOf(window: OpenWindow, key: string, displays: Display[]): string[] {
  const text = window[key as 'app_id' | 'title' | 'xdg_tag' | 'output']
  if (text === null) return []
  const display = key === 'output' ? displays.find((display) => display.name === text) : null
  return [text, display?.description ?? ''].filter((text, index) => index === 0 || text)
}

/** Matches only this text. */
export function exactPattern(text: string): string {
  return `^${text.replace(/[\\^$.*+?()[\]{}|]/g, '\\$&')}$`
}
