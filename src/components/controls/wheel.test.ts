import ValueControl from '@/components/controls/ValueControl.vue'
import { createAppI18n } from '@/i18n'
import type { ControlKind, Setting } from '@/lib/sections'
import { makeSetting } from '@/test/control'
import { makeOption } from '@/test/state'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia } from 'pinia'

const values: Record<ControlKind, unknown> = {
  switch: true,
  number: 5,
  menu: 'a',
  text: 'x',
  color: '#112233FF',
  toml: ['x'],
  list: ['x', 'y'],
  checks: ['a'],
  point: [1, 2],
  kind: 3,
  form: 1.5,
  path: '/x',
  mode: '800x600',
}

// People scroll the page with the pointer over the controls. That must never change a setting.
test.each(Object.entries(values))('the scroll wheel scrolls the page and leaves a %s alone', async (control, value) => {
  const setting: Setting = {
    path: ['a'],
    schemaPath: 'a',
    option: makeOption({ path: 'a', type: 'int', min: 0, max: 9, values: ['a', 'b'] }),
    control: control as ControlKind,
    description: { label: 'A', description: null, unit: null, restart: false },
    value,
    origin: null,
    overridden: false,
    needsRestart: false,
    fields: [makeSetting({ path: 'a.b', type: 'float', min: 0, max: 9 }, { path: ['a', 'b'] })],
  }
  const wrapper = mount(ValueControl, {
    props: { setting, value, disabled: false },
    attachTo: document.body,
    global: { plugins: [createPinia(), createAppI18n('en')] },
  })
  const state = () => [document.body.innerHTML, ...wrapper.findAll('input').map((input) => input.element.value)]

  // The slider and the menu finish drawing just after they appear.
  await flushPromises()
  const root = wrapper.element as HTMLElement
  const swatch = control === 'color' && root.querySelector('button')
  if (swatch) swatch.click()
  await flushPromises()
  const picker = [...document.querySelectorAll<HTMLElement>('[data-slot=popover-content], [data-slot=popover-content] *')]
  expect(picker.length > 0).toBe(control === 'color')
  for (const element of [root, ...root.querySelectorAll<HTMLElement>('*'), ...picker]) {
    element.focus()
    await flushPromises()
    const before = state()
    const wheel = new WheelEvent('wheel', { deltaY: 100, bubbles: true, cancelable: true })
    element.dispatchEvent(wheel)
    await flushPromises()
    expect(wheel.defaultPrevented).toBe(false)
    expect(state()).toEqual(before)
  }
  wrapper.unmount()
})
