import type { Theme } from '@/bindings/Theme'
import { contrast, startThemeSync, themeToCssVars } from '@/lib/theme'
import { emit } from '@tauri-apps/api/event'
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'

const dark: Theme = {
  background: '#141419FF',
  text_primary: '#E8E8EAFF',
  text_muted: '#8A8A92FF',
  accent_primary: '#7AA3FFFF',
  accent_secondary: '#F5C96BFF',
  warning: '#F5C96BFF',
  error: '#FF6B6BFF',
  corner_radius: 10,
}
const vars = (theme: Partial<Theme> = {}) => themeToCssVars({ ...dark, ...theme })

test('maps Umbriel colors', () => {
  expect(vars()).toMatchObject({
    '--background': '#141419',
    '--foreground': '#e8e8ea',
    '--muted-foreground': '#8a8a92',
    '--primary': '#7aa3ff',
    '--destructive': '#ff6b6b',
  })
})

test('drops transparency, so the window is never see-through', () => {
  expect(vars({ background: '#14141980' })['--background']).toBe('#141419')
})

test('text on the accent is readable', () => {
  for (const accent_primary of ['#7AA3FF', '#1D4ED8', '#FFE066', '#808080']) {
    const css = vars({ accent_primary })
    expect(contrast(css['--primary-foreground']!, css['--primary']!)).toBeGreaterThanOrEqual(4.5)
  }
})

test('light themes work', () => {
  const css = vars({ background: '#FAFAFA', text_primary: '#1A1A1A' })
  expect(contrast(css['--foreground']!, css['--card']!)).toBeGreaterThanOrEqual(4.5)
})

test('scrollbars and other system parts follow the background', () => {
  expect(vars()['color-scheme']).toBe('dark')
  expect(vars({ background: '#FAFAFA', text_primary: '#1A1A1A' })['color-scheme']).toBe('light')
})

test('corner radius is limited', () => {
  expect([0, 10, 60].map((corner_radius) => vars({ corner_radius })['--radius'])).toEqual(['0px', '10px', '16px'])
})

test('applies the current colors, then every change', async () => {
  mockIPC((command) => (command === 'current_theme' ? dark : undefined), { shouldMockEvents: true })
  const background = () => document.documentElement.style.getPropertyValue('--background')

  await startThemeSync()
  expect(background()).toBe('#141419')
  await emit('theme-changed', { ...dark, background: '#0B1613FF' })
  expect(background()).toBe('#0b1613')
  clearMocks()
})
