import ChordInput from '@/components/controls/ChordInput.vue'
import { createAppI18n } from '@/i18n'
import { buttonIn, click, outside } from '@/test/app'
import { makeSetting, openControl } from '@/test/control'
import { emit } from '@tauri-apps/api/event'
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import { createPinia } from 'pinia'

beforeEach(() => mockIPC(() => undefined, { shouldMockEvents: true }))
afterEach(clearMocks)
// Runs before the mocks go.
enableAutoUnmount(afterEach)

const setting = makeSetting({ path: 'global_shortcuts.<name>.<name>', format: 'chord' })

test('a typed shortcut is saved as typed', async () => {
  const { field, saved } = openControl(setting, 'Mod+A')
  await field('Thing').setValue('mod+b')
  await field('Thing').trigger('blur')
  expect(saved).toEqual(['mod+b'])
})

test('nonsense is not saved', async () => {
  const { field, saved, wrapper } = openControl(setting, 'Mod+A')
  await field('Thing').setValue('Mod++')
  await field('Thing').trigger('blur')
  expect(saved).toEqual([])
  expect(wrapper.get('[role=alert]').text()).toBe('Not a shortcut. Write it like Mod+Shift+K.')
})

test('an empty one turns the shortcut of the app off', async () => {
  const { field, saved } = openControl(setting, 'Mod+A')
  await field('Thing').setValue('')
  await field('Thing').trigger('blur')
  expect(saved).toEqual([''])
})

test('a recorded shortcut is saved', async () => {
  const { button, saved } = openControl(setting, '')
  await button('Record').trigger('click')
  await flushPromises()
  await emit('recording-ended', 'Super+K')
  await flushPromises()
  expect(saved).toEqual(['Mod+K'])
})

test('an app shortcut has no mouse buttons, a keybind has', async () => {
  expect(openControl(setting, 'Mod+A').button('Mouse')).toBeUndefined()
  const wrapper = mount(ChordInput, {
    props: { label: 'Keys', value: 'Ctrl+Shift+A', hasMouse: true },
    attachTo: document.body,
    global: { plugins: [createPinia(), createAppI18n('en')] },
  })
  const pick = async (name: string) => {
    await buttonIn(wrapper, 'Mouse').trigger('keydown', { key: 'Enter' })
    await flushPromises()
    await click(outside(name, '[role=menuitem]'))
  }
  await pick('Wheel up')
  await wrapper.setProps({ value: '' })
  await pick('Back button')
  expect(wrapper.emitted('change')).toEqual([['Ctrl+Shift+WheelUp'], ['Mod+MouseBack']])
})
