import SettingRow from '@/components/settings/SettingRow.vue'
import { createAppI18n } from '@/i18n'
import { buildSections, type ControlKind, type Setting } from '@/lib/sections'
import { makeOption, makeState } from '@/test/state'
import { mount } from '@vue/test-utils'
import { createPinia } from 'pinia'

const settings = buildSections(makeState(), 'en')
  .flatMap((section) => section.cards)
  .flatMap((card) => card.settings)

function row(schemaPath: string, change: Partial<Setting> = {}) {
  const setting = { ...settings.find((setting) => setting.schemaPath === schemaPath)!, ...change }
  return mount(SettingRow, { props: { setting }, global: { plugins: [createPinia(), createAppI18n('en')] } })
}

test('shows label, help and value', () => {
  const wrapper = row('appearance.border_width', { value: 7 })
  expect(wrapper.text()).toContain('Border width')
  expect(wrapper.text()).toContain('How thick the line around each window is')
  expect(wrapper.text()).toContain('px')
  expect(wrapper.find('input').element.value).toBe('7')
})

test('shows the file name when the setting is changed', () => {
  const file = '/home/u/.config/umbriel/general.toml'
  const wrapper = row('appearance.border_width', { origin: { path: [], file, line: 22, also_in: [] } })
  const label = wrapper.findAll('[title]').find((element) => element.text() === 'general.toml')!
  expect(label.attributes('title')).toContain(file)
  expect(label.attributes('title')).toContain('22')
})

test('an unset setting has no file label', () => {
  expect(row('appearance.border_width').find('[title]').exists()).toBe(false)
})

test('says when there is no description yet', () => {
  const description = { label: 'X', description: null, unit: null, restart: false }
  expect(row('appearance.border_width', { description }).text()).toContain('No description yet')
})

test('shows what limits a setting', () => {
  expect(row('general.show_cheatsheet', { overridden: true }).text()).toContain('Temporarily overridden')
  expect(row('general.xwayland').text()).toContain('Restart required')
  const unknown = row('general.xwayland', { needsRestart: true }).text()
  expect(unknown).toContain('Available after restarting Umbriel')
  expect(unknown).not.toContain('Restart required')
})

test('a value that is not set says so, for every kind of control', () => {
  for (const control of ['switch', 'number', 'menu', 'text', 'color', 'toml'] satisfies ControlKind[]) {
    const option = makeOption({ path: 'a', type: 'int' })
    expect(row('appearance.border_width', { control, value: null, option }).text()).toContain('Not set')
  }
})

test('a value outside the menu options is still shown', () => {
  expect(row('appearance.corner_shape', { value: 'future_mode' }).text()).toContain('future_mode')
})

test('a value of an unexpected type is still shown', () => {
  expect(row('appearance.border_width', { value: 'auto' }).text()).toContain('auto')
  expect(row('general.xwayland', { value: 'later' }).text()).toContain('later')
})

test('lists and tables are readable text', () => {
  // Curves are the only setting without a control of their own.
  const control = 'toml'
  expect(row('appearance.title_bar.buttons', { control, value: ['a', 'b'] }).text()).toContain('a, b')
  expect(row('appearance.title_bar.buttons', { control, value: [] }).text()).toContain('Empty list')
  const table = row('appearance.title_bar.buttons', { control, value: { action: 'spawn x', repeat: false } }).text()
  expect(table).toContain('action = spawn x')
  expect(table).toContain('repeat = false')
})

test('numbers have a slider only when the range is small', () => {
  const slider = (min: number | null, max: number | null) => {
    const option = makeOption({ path: 'a', type: 'int', min, max })
    return row('appearance.border_width', { option, value: 5 }).find('[role=slider]').exists()
  }
  expect([slider(0, 100), slider(0, 5000), slider(0, null)]).toEqual([true, false, false])
})

test('fractions are not shown with rounding noise', () => {
  const value = 0.5199999809265137
  expect(row('appearance.drag_opacity', { value }).find('input').element.value).toBe('0.52')
})

test('every control is named after its setting', () => {
  const examples: [ControlKind, unknown][] = [
    ['switch', true],
    ['number', 3],
    ['menu', 'smooth'],
    ['text', 'x'],
    ['color', '#112233FF'],
    ['toml', ['x']],
    ['toml', null],
  ]
  const option = makeOption({ path: 'a', type: 'int', min: 0, max: 9 })
  for (const [control, value] of examples) {
    const wrapper = row('appearance.corner_shape', { control, value, option })
    const controls = wrapper.findAll('input:not([aria-hidden]), button, [role=slider], [role=group]')
    expect(controls.length, control).toBeGreaterThan(0)
    for (const element of controls) expect(element.attributes('aria-label'), control).toContain('Corner shape')
  }
})

test('rows the user named, such as keybinds, do not ask for a description', () => {
  const description = { label: 'Mod+T', description: null, unit: null, restart: false }
  const setting = { schemaPath: 'keybinds.<name>', description, control: 'toml' as const, value: 'spawn x' }
  expect(row('appearance.border_width', setting).text()).not.toContain('No description yet')
})
