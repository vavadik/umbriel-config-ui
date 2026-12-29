import type { Theme } from '@/bindings/Theme'
import { ipc } from './ipc'

const READABLE = 4.5
const LARGEST_RADIUS = 16

/** Colors are mixed here, not in CSS, so tests can check that text stays readable. */
export function themeToCssVars(theme: Theme): Record<string, string> {
  const background = opaque(theme.background)
  const text = opaque(theme.text_primary)
  const accent = opaque(theme.accent_primary)
  const card = mix(background, text, 0.05)
  const field = mix(background, text, 0.1)
  const onAccent = [background, text, '#000000', '#ffffff'].find((color) => contrast(color, accent) >= READABLE)!

  return {
    '--background': background,
    '--foreground': text,
    '--card': card,
    '--card-foreground': text,
    '--popover': card,
    '--popover-foreground': text,
    '--primary': accent,
    '--primary-foreground': onAccent,
    '--secondary': field,
    '--secondary-foreground': text,
    '--muted': field,
    '--muted-foreground': opaque(theme.text_muted),
    '--accent': field,
    '--accent-foreground': text,
    '--destructive': opaque(theme.error),
    '--warning': opaque(theme.warning),
    '--border': mix(background, text, 0.14),
    '--input': mix(background, text, 0.22),
    '--ring': accent,
    'color-scheme': luminance(background) < luminance(text) ? 'dark' : 'light',
    '--radius': `${Math.min(theme.corner_radius, LARGEST_RADIUS)}px`,
  }
}

/** Keeps the app in Umbriel's colors. Subscribes first, so no change is missed. */
export async function startThemeSync(): Promise<void> {
  await ipc.onThemeChanged(apply)
  const theme = await ipc.currentTheme()
  if (theme) apply(theme)
}

function apply(theme: Theme) {
  for (const [name, value] of Object.entries(themeToCssVars(theme))) {
    document.documentElement.style.setProperty(name, value)
  }
}

/** WCAG contrast ratio of two `#rrggbb` colors, from 1 to 21. */
export function contrast(first: string, second: string): number {
  const [dark, light] = [luminance(first), luminance(second)].sort((a, b) => a - b)
  return (light! + 0.05) / (dark! + 0.05)
}

function luminance(color: string): number {
  const [red, green, blue] = channels(color).map((channel) => {
    const value = channel / 255
    return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4
  })
  return 0.2126 * red! + 0.7152 * green! + 0.0722 * blue!
}

function opaque(color: string): string {
  return color.slice(0, 7).toLowerCase()
}

function mix(base: string, other: string, amount: number): string {
  const others = channels(other)
  const mixed = channels(base).map((channel, index) => Math.round(channel + (others[index]! - channel) * amount))
  return `#${mixed.map((channel) => channel.toString(16).padStart(2, '0')).join('')}`
}

function channels(color: string): number[] {
  return [1, 3, 5].map((start) => parseInt(color.slice(start, start + 2), 16))
}
