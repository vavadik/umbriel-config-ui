import { makeSetting, openControl } from '@/test/control'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'

enableAutoUnmount(afterEach)

const named = (label: string) => ({ label, description: null, unit: null, restart: false })
const axis = (key: string) =>
  makeSetting({ path: `s.${key}`, type: 'float', min: 0.1, max: 10 }, { path: ['s', key], description: named(key) })
const factor = makeSetting({ path: 's', type: 'float_or_table', min: 0.1, max: 10 }, { fields: ['horizontal', 'vertical'].map(axis) })
const bind = makeSetting(
  { path: 'keybinds.<name>', type: 'string_or_table' },
  {
    path: ['keybinds', 'Mod+Q'],
    fields: [
      makeSetting({ type: 'string' }, { path: ['keybinds', 'Mod+Q', 'action'], description: named('Action') }),
      makeSetting({ type: 'bool', default: true }, { path: ['keybinds', 'Mod+Q', 'repeat'], description: named('Repeat') }),
      makeSetting({ type: 'int' }, { path: ['keybinds', 'Mod+Q', 'cooldown_ms'], description: named('Cooldown') }),
    ],
  },
)

async function type(control: ReturnType<typeof openControl>, label: string, text: string) {
  await control.field(label).setValue(text)
  await control.field(label).trigger('blur')
  await flushPromises()
}

test('a plain value stays plain', async () => {
  const control = openControl(factor, 1.5)
  expect(control.wrapper.findAll('input')).toHaveLength(1)
  await type(control, 'Thing', '2')
  expect(control.saved).toEqual([2])
})

test('a part keeps the plain value for the others', async () => {
  const control = openControl(factor, 1.5)
  await control.button('More options').trigger('click')
  await type(control, 'horizontal', '3')
  await type(control, 'horizontal', '')
  expect(control.saved).toEqual([{ horizontal: 3, vertical: 1.5 }, 1.5])
})

test('an option turns an action into a table, and back', async () => {
  const control = openControl(bind, 'window-close')
  await control.button('More options').trigger('click')
  await control.wrapper.get('[role=switch]').trigger('click')
  await flushPromises()
  await type(control, 'Thing', 'overview-toggle')
  await type(control, 'Cooldown', '5')
  await type(control, 'Cooldown', '')
  expect(control.saved).toEqual([
    { action: 'window-close', repeat: false },
    { action: 'overview-toggle', repeat: false },
    { action: 'overview-toggle', repeat: false, cooldown_ms: 5 },
    { action: 'overview-toggle', repeat: false },
  ])
  // Back to the standard is the same as not set.
  await control.wrapper.get('[role=switch]').trigger('click')
  expect(control.saved.at(-1)).toBe('overview-toggle')
})

test('a table from the file stays a table', async () => {
  const control = openControl(bind, { action: 'window-close', cooldown_ms: 5 })
  expect(control.field('Cooldown').element.value).toBe('5')
  await type(control, 'Cooldown', '')
  expect(control.saved).toEqual([{ action: 'window-close' }])
})
