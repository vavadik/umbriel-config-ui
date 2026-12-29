import type { SchemaOption } from '@/bindings/SchemaOption'
import ValueControl from '@/components/controls/ValueControl.vue'
import { createAppI18n } from '@/i18n'
import { controlFor, type Setting } from '@/lib/sections'
import { mount } from '@vue/test-utils'
import { createPinia } from 'pinia'
import { makeOption } from './state'

/** A setting on its own, without a page or a config around it. */
export function makeSetting(option: Partial<SchemaOption>, change: Partial<Setting> = {}): Setting {
  const full = makeOption({ path: 'a', type: 'string', ...option })
  return {
    path: full.path.split('.'),
    schemaPath: full.path,
    option: full,
    control: controlFor(full),
    description: { label: 'Thing', description: null, unit: null, restart: false },
    value: null,
    origin: null,
    overridden: false,
    needsRestart: false,
    fields: [],
    field: [],
    entry: null,
    draft: null,
    ...change,
  }
}

/** Mounts the control a setting gets, and uses every value it emits, like the app does. */
export function openControl(setting: Setting, value: unknown = null, disabled = false) {
  const saved: unknown[] = []
  const wrapper = mount(ValueControl, {
    props: {
      setting,
      value,
      disabled,
      onChange: (next: unknown) => {
        saved.push(next)
        void wrapper.setProps({ value: next })
      },
    },
    attachTo: document.body,
    global: { plugins: [createPinia(), createAppI18n('en')] },
  })
  const field = (label: string) => wrapper.get<HTMLInputElement>(`input[aria-label="${label}"]`)
  const button = (label: string) =>
    wrapper.findAll('button').find((button) => button.attributes('aria-label') === label || button.text() === label)!
  return { wrapper, saved, field, button }
}
