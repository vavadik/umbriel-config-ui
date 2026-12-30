import type { AppMessage } from '@/bindings/AppMessage'
import type { Change } from '@/bindings/Change'
import type { ConfigState } from '@/bindings/ConfigState'
import type { SaveResult } from '@/bindings/SaveResult'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import { Select } from '@/components/ui/select'
import { Slider } from '@/components/ui/slider'
import { createAppI18n } from '@/i18n'
import { UNSET } from '@/lib/editable'
import { defaultValues, makeOption, makeState, makeTree, setValue } from '@/test/state'
import { useConfigStore } from '@/stores/config'
import { emit } from '@tauri-apps/api/event'
import { clearMocks, mockIPC, mockWindows } from '@tauri-apps/api/mocks'
import { enableAutoUnmount, flushPromises, mount, type VueWrapper } from '@vue/test-utils'
import { createPinia } from 'pinia'
import App from './App.vue'

const schema = {
  version: 1,
  options: [
    makeOption({ path: 'appearance.on', type: 'bool', default: true }),
    makeOption({ path: 'appearance.maybe', type: 'bool' }),
    makeOption({ path: 'appearance.shape', type: 'enum', values: ['round', 'sharp'], default: 'round' }),
    makeOption({ path: 'appearance.style', type: 'enum', values: ['a', 'b'] }),
    makeOption({ path: 'appearance.opacity', type: 'float', min: 0, max: 1, default: 0.8999999761581421 }),
    makeOption({ path: 'appearance.width', type: 'int', min: 0, max: 5000, default: 12 }),
    makeOption({ path: 'appearance.count', type: 'int', min: 1 }),
    makeOption({ path: 'appearance.font', type: 'string', default: 'Sans' }),
    makeOption({ path: 'appearance.note', type: 'string' }),
    makeOption({ path: 'appearance.list', type: 'string_array', format: 'bezier', default: ['a', 'b'] }),
  ],
} as unknown as ConfigState['schema']

// The last one runs first, and unmounting still needs the mocks.
afterEach(() => vi.useRealTimers())
afterEach(clearMocks)
enableAutoUnmount(afterEach)

type Reply = (changes: Change[]) => SaveResult | Promise<SaveResult>

/** Opens the app on an Umbriel that uses whatever is saved. */
async function open(start: Partial<ConfigState> = {}, replace?: Reply) {
  let state = makeState({ schema, ...start })
  const calls: [string, unknown][] = []
  const saves: Change[][] = []
  const answer: Reply = (changes) => {
    const values = structuredClone(state.values) as Parameters<typeof setValue>[0]
    for (const { path, action } of changes) {
      const option = schema.options.find((option) => option.path === path.join('.'))!
      setValue(values, path, action.kind === 'set' ? action.value : (option.default as JsonValue))
    }
    state = { ...state, values, undo: { kind: 'settings', paths: changes.map(({ path }) => path) } }
    return { state, applied: true }
  }
  mockWindows('main')
  mockIPC(
    (command, payload) => {
      if (command === 'load_config') return state
      if (command === 'current_theme' || command === 'leftover_trial') return null
      calls.push([command, payload])
      if (command === 'save_changes') {
        const changes = (payload as { request: { value: Change[] } }).request.value
        saves.push(changes)
        return (replace ?? answer)(changes)
      }
      if (command === 'undo_save') return { kind: 'saved', value: { state: (state = { ...state, undo: null }), applied: true } }
      if (command === 'create_config') return (state = { ...state, is_user_config: true, can_save: true })
      if (command === 'clear_override') {
        state = { ...state, overridden: [] }
        return { kind: 'saved', value: { state, applied: true } }
      }
    },
    { shouldMockEvents: true },
  )
  const app = mount(App, { attachTo: document.body, global: { plugins: [createPinia(), createAppI18n('en')] } })
  await flushPromises()
  const set = (next: Partial<ConfigState>) => (state = { ...state, ...next })
  return { app, calls, saves, set, answer }
}

const input = (app: VueWrapper, label: string) => app.find<HTMLInputElement>(`main input[aria-label="${label}"]`)
const toggle = (app: VueWrapper, label: string) => app.find(`main [role=switch][aria-label="${label}"]`)
const button = (app: VueWrapper, text: string) => app.findAll('button').find((button) => button.text() === text)
const menu = (app: VueWrapper, label: string) =>
  app.findAllComponents(Select).find((select) => select.find(`[aria-label="${label}"]`).exists())!
const slider = (app: VueWrapper) => app.findComponent(Slider)
const notice = (app: VueWrapper) => app.find('[data-notice]')
const one = (name: string, value: unknown) => [[{ path: ['appearance', name], action: { kind: 'set', value } }]]
const reset = (name: string) => [[{ path: ['appearance', name], action: { kind: 'reset' } }]]
const failure: AppMessage = { code: 'save_rejected', params: { detail: 'too odd', file: '/c/a.toml', line: '2' } }

const general = '/c/general.toml'
const setIn = (name: string, also_in: string[] = []) => ({
  tree: makeTree({
    files: [general, ...also_in].map((path) => ({ path, owner: 'user' as const, optional: false, exists: true, read_only: null })),
    origins: [{ path: ['appearance', name], file: general, line: 3, also_in }],
  }),
})

test('a switch and a menu save at once', async () => {
  const { app, saves } = await open()
  await toggle(app, 'On').trigger('click')
  menu(app, 'Shape').vm.$emit('update:modelValue', 'sharp')
  await flushPromises()
  expect(saves).toEqual([...one('on', false), ...one('shape', 'sharp')])
  expect(toggle(app, 'On').attributes('aria-checked')).toBe('false')
  expect(menu(app, 'Shape').text()).toContain('sharp')
})

test('a slider saves once, on release', async () => {
  vi.useFakeTimers()
  const { app, saves } = await open()
  await slider(app).trigger('pointerdown')
  for (let step = 1; step <= 10; step++) slider(app).vm.$emit('update:modelValue', [step / 20])
  await flushPromises()
  expect(input(app, 'Opacity').element.value).toBe('0.5')
  expect(saves).toEqual([])
  slider(app).vm.$emit('valueCommit', [0.5])
  await flushPromises()
  expect(saves).toEqual(one('opacity', 0.5))
})

test('arrow keys on a slider save after a short pause', async () => {
  vi.useFakeTimers()
  const { app, saves } = await open()
  const thumb = app.find('main [role=slider]')
  await thumb.trigger('keydown', { key: 'ArrowRight' })
  await vi.advanceTimersByTimeAsync(300)
  await thumb.trigger('keydown', { key: 'ArrowRight' })
  await vi.advanceTimersByTimeAsync(300)
  expect(saves).toEqual([])
  await vi.advanceTimersByTimeAsync(150)
  // Without the noise of 32-bit fractions.
  expect(saves).toEqual(one('opacity', 0.92))
})

test('leaving the page keeps a slider change that is still waiting', async () => {
  const { app, saves } = await open()
  await app.find('main [role=slider]').trigger('keydown', { key: 'ArrowRight' })
  await button(app, 'Layout')!.trigger('click')
  await flushPromises()
  expect(saves).toEqual(one('opacity', 0.91))
})

test('a number field saves on Enter and on leaving, not while typing', async () => {
  const { app, saves } = await open()
  const field = input(app, 'Width')
  await field.trigger('blur')
  await field.setValue('20')
  expect(saves).toEqual([])
  await field.trigger('keydown', { key: 'Enter' })
  await field.trigger('blur')
  await flushPromises()
  expect(saves).toEqual(one('width', 20))
  await field.setValue('30')
  await field.trigger('blur')
  await flushPromises()
  expect(saves).toHaveLength(2)
  await field.setValue('99')
  await field.trigger('keydown', { key: 'Escape' })
  await field.trigger('blur')
  expect(field.element.value).toBe('30')
  expect(saves).toHaveLength(2)
})

test('a number outside the range is not sent', async () => {
  const { app, saves } = await open()
  const field = input(app, 'Width')
  for (const [text, message] of [
    ['5001', 'between 0 and 5000'],
    ['1.5', 'whole number'],
    ['wide', 'whole number'],
    ['', 'whole number'],
  ] as const) {
    await field.setValue(text)
    await field.trigger('keydown', { key: 'Enter' })
    expect(app.find('main [role=alert]').text(), text).toContain(message)
    expect(field.attributes('aria-invalid')).toBe('true')
  }
  await input(app, 'Count').setValue('0')
  await input(app, 'Count').trigger('blur')
  expect(app.find('main').text()).toContain('at least 1')
  expect(saves).toEqual([])
  await field.trigger('keydown', { key: 'Escape' })
  expect(field.element.value).toBe('12')
})

test('fractions are shown without noise', async () => {
  const { app } = await open()
  expect(input(app, 'Opacity').element.value).toBe('0.9')
})

test('an unset value can be set, and unset again', async () => {
  const { app, saves } = await open()
  expect(menu(app, 'Maybe').text()).toContain('Not set')
  expect(menu(app, 'Style').text()).toContain('Not set')
  expect(input(app, 'Count').element.value).toBe('')
  expect(input(app, 'Note').element.value).toBe('')
  menu(app, 'Maybe').vm.$emit('update:modelValue', 'off')
  await flushPromises()
  expect(menu(app, 'Maybe').text()).toContain('Off')
  menu(app, 'Style').vm.$emit('update:modelValue', 'b')
  await input(app, 'Count').setValue('4')
  await input(app, 'Count').trigger('blur')
  await flushPromises()
  expect(saves.splice(0)).toEqual([...one('maybe', false), ...one('style', 'b'), ...one('count', 4)])

  menu(app, 'Maybe').vm.$emit('update:modelValue', UNSET)
  menu(app, 'Style').vm.$emit('update:modelValue', UNSET)
  await input(app, 'Count').setValue('')
  await input(app, 'Count').trigger('blur')
  await flushPromises()
  expect(saves).toEqual([...reset('maybe'), ...reset('style'), ...reset('count')])
  expect(menu(app, 'Maybe').text()).toContain('Not set')
})

test('a failed save puts the old value back and says why', async () => {
  let fail = true
  const { app, answer } = await open({}, (changes) => {
    if (fail) throw failure
    return answer(changes)
  })
  await toggle(app, 'On').trigger('click')
  await flushPromises()
  expect(toggle(app, 'On').attributes('aria-checked')).toBe('true')
  expect(app.find('main [role=alert]').text()).toContain('too odd')
  fail = false
  await toggle(app, 'On').trigger('click')
  await flushPromises()
  expect(app.find('main [role=alert]').exists()).toBe(false)
  expect(toggle(app, 'On').attributes('aria-checked')).toBe('false')
})

test('after a conflict the page shows the values from the files', async () => {
  const conflict: AppMessage = { code: 'save_file_changed', params: { file: general } }
  const { app, set } = await open({}, () => {
    throw conflict
  })
  set({ values: setValue(defaultValues(schema.options), ['appearance', 'width'], 77) })
  await toggle(app, 'On').trigger('click')
  await flushPromises()
  expect(app.find('main [role=alert]').text()).toContain('changed outside the app')
  expect(input(app, 'Width').element.value).toBe('77')
})

test('four quick clicks end on the last value', async () => {
  const waiting: (() => void)[] = []
  const { app, saves, answer } = await open({}, async (changes) => {
    await new Promise<void>((resolve) => waiting.push(resolve))
    return answer(changes)
  })
  const checked = () => toggle(app, 'On').attributes('aria-checked')
  for (let click = 0; click < 4; click++) await toggle(app, 'On').trigger('click')
  expect(checked()).toBe('true')
  for (let reply = 0; reply < 4; reply++) {
    await flushPromises()
    // One at a time, and never an older value on the way.
    expect(waiting).toHaveLength(1)
    waiting.pop()!()
    await flushPromises()
    expect(checked()).toBe('true')
  }
  expect(saves.map(([change]) => (change!.action as { value: unknown }).value)).toEqual([false, true, false, true])
})

test('a half-typed text survives a reload', async () => {
  const { app, set } = await open()
  await input(app, 'Font').setValue('Mono')
  set({ values: setValue(defaultValues(schema.options), ['appearance', 'font'], 'Serif') })
  await emit('config-changed')
  await flushPromises()
  expect(input(app, 'Font').element.value).toBe('Mono')
  await input(app, 'Font').trigger('keydown', { key: 'Escape' })
  expect(input(app, 'Font').element.value).toBe('Serif')
})

test('says what was saved, with Undo, for eight seconds', async () => {
  vi.useFakeTimers()
  const { app, calls } = await open()
  await toggle(app, 'On').trigger('click')
  await vi.advanceTimersByTimeAsync(7000)
  expect(notice(app).text()).toContain('On')
  await notice(app).trigger('pointerenter')
  await vi.advanceTimersByTimeAsync(20_000)
  expect(notice(app).exists()).toBe(true)
  await notice(app).trigger('pointerleave')
  await notice(app).trigger('focusin')
  await vi.advanceTimersByTimeAsync(20_000)
  expect(notice(app).exists()).toBe(true)
  await notice(app).trigger('focusout')
  await vi.advanceTimersByTimeAsync(8100)
  expect(notice(app).exists()).toBe(false)

  await toggle(app, 'On').trigger('click')
  await vi.advanceTimersByTimeAsync(10)
  await notice(app).find('button').trigger('click')
  await vi.advanceTimersByTimeAsync(10)
  expect(calls.at(-1)![0]).toBe('undo_save')
  expect(notice(app).text()).toContain('Undone')
})

test.each([
  ['import', 'the imported config'],
  ['restore', 'the restored backup'],
] as const)('an undone %s has a name', async (kind, name) => {
  const { app } = await open({ undo: { kind } })
  await app.get('header [data-undo]').trigger('click')
  await flushPromises()
  expect(notice(app).text()).toContain(`Undone: ${name}`)
})

test('says when Umbriel still uses the old value', async () => {
  const { app } = await open({}, () => ({ state: makeState({ schema }), applied: false }))
  await toggle(app, 'On').trigger('click')
  await flushPromises()
  expect(notice(app).text()).toContain('still uses the old value')
})

test('undo stays available in the header and on Ctrl+Z', async () => {
  const { app, calls } = await open()
  const undo = () => app.find('header [data-undo]')
  const undone = () => calls.filter(([command]) => command === 'undo_save').length
  const press = (target: Element) =>
    target.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', ctrlKey: true, bubbles: true }))
  expect(undo().attributes('disabled')).toBeDefined()
  press(document.body)
  await flushPromises()
  expect(undone()).toBe(0)

  await toggle(app, 'On').trigger('click')
  await flushPromises()
  press(input(app, 'Font').element)
  await flushPromises()
  expect(undone()).toBe(0)
  press(document.body)
  await flushPromises()
  expect(undone()).toBe(1)
  expect(undo().attributes('disabled')).toBeDefined()

  await toggle(app, 'On').trigger('click')
  await flushPromises()
  await undo().trigger('click')
  await flushPromises()
  expect(undone()).toBe(2)

  await toggle(app, 'On').trigger('click')
  await flushPromises()
  useConfigStore().uses = { name: 'x', uses: [] }
  await flushPromises()
  expect(document.querySelector('[role=alertdialog], [role=dialog]')).not.toBeNull()
  press(document.body)
  await flushPromises()
  expect(undone()).toBe(2)
})

test('reset asks only when several files change', async () => {
  const one = await open(setIn('width'))
  await button(one.app, 'Reset')!.trigger('click')
  await flushPromises()
  expect(one.saves).toEqual(reset('width'))
  one.app.unmount()

  const { app, saves } = await open(setIn('width', ['/c/extra.toml']))
  await button(app, 'Reset')!.trigger('click')
  await flushPromises()
  const dialog = document.querySelector('[role=alertdialog]')!
  expect(dialog.textContent).toContain('general.toml')
  expect(dialog.textContent).toContain('extra.toml')
  expect(saves).toEqual([])
  const confirm = [...dialog.querySelectorAll('button')].find((button) => button.textContent!.trim() === 'Reset')!
  confirm.click()
  await flushPromises()
  expect(saves).toEqual(reset('width'))
})

test('emptying a text asks too when several files change', async () => {
  const { app, saves } = await open(setIn('note', ['/c/extra.toml']))
  const note = input(app, 'Note')
  await note.setValue('Serif')
  await note.trigger('blur')
  await flushPromises()
  expect(saves).toHaveLength(1)
  const empty = async () => {
    await note.setValue('')
    await note.trigger('blur')
    await flushPromises()
    return document.querySelector('[role=alertdialog]')!
  }
  const press = async (dialog: Element, text: string) => {
    ;[...dialog.querySelectorAll('button')].find((button) => button.textContent!.trim() === text)!.click()
    await flushPromises()
  }
  expect((await empty()).textContent).toContain('extra.toml')
  expect(saves).toHaveLength(1)
  await press(document.querySelector('[role=alertdialog]')!, 'Cancel')
  expect(saves).toHaveLength(1)
  expect(note.element.value).toBe('Serif')
  await press(await empty(), 'Reset')
  expect(saves.at(-1)).toEqual(reset('note')[0])
})

test('a temporary value can be cleared', async () => {
  const { app, calls } = await open({ overridden: [['appearance', 'width']], can_save: false })
  await button(app, 'Clear')!.trigger('click')
  await flushPromises()
  expect(calls).toEqual([['clear_override', { path: ['appearance', 'width'] }]])
  expect(app.text()).not.toContain('Temporarily overridden')
})

test('without a config, one can be created', async () => {
  const { app, calls } = await open({ is_user_config: false, can_save: false })
  expect(toggle(app, 'On').attributes('disabled')).toBeDefined()
  await button(app, 'Create my config')!.trigger('click')
  await flushPromises()
  expect(calls).toEqual([['create_config', {}]])
  expect(toggle(app, 'On').attributes('disabled')).toBeUndefined()
  expect(app.text()).not.toContain("don't have your own")
})

test('says why a value can not be changed', async () => {
  const locked = setIn('width')
  locked.tree.files[0]!.read_only = 'permission' as never
  const { app } = await open(locked)
  expect(input(app, 'Width').attributes('disabled')).toBeDefined()
  expect(app.find('main').text()).toContain("can't write to general.toml")
  expect(button(app, 'Reset')).toBeUndefined()
  app.unmount()

  const broken = await open({ can_save: false, diagnostics: [{ severity: 'error', message: 'm', file: null, line: null, column: null }] })
  expect(broken.app.text()).toContain("can't change anything until this is fixed")
})

test('a curve is edited as TOML', async () => {
  let fail = true
  const next = makeState({ schema, values: setValue(defaultValues(schema.options), ['appearance', 'list'], ['c']) })
  const { app, saves } = await open({}, () => {
    if (fail) throw failure
    return { state: next, applied: true }
  })
  const field = input(app, 'List')
  expect(field.element.value).toBe('["a", "b"]')
  await field.setValue("['c']")
  await field.trigger('keydown', { key: 'Enter' })
  await field.trigger('blur')
  await flushPromises()
  const change = [{ path: ['appearance', 'list'], action: { kind: 'set_toml', value: "['c']" } }]
  expect(saves).toEqual([change])
  // Nobody wants to type a long list twice.
  expect(field.element.value).toBe("['c']")
  expect(app.find('main [role=alert]').text()).toContain('too odd')

  fail = false
  await field.trigger('keydown', { key: 'Enter' })
  await flushPromises()
  expect(saves).toEqual([change, change])
  expect(field.element.value).toBe('["c"]')
})

test('a value Umbriel leaves out shows its default', async () => {
  // Umbriel reports only the display settings that a file sets.
  const { app, saves } = await open({ values: setValue(defaultValues(schema.options), ['appearance', 'on'], null) })
  expect(toggle(app, 'On').attributes('aria-checked')).toBe('true')
  await toggle(app, 'On').trigger('click')
  await flushPromises()
  expect(saves).toEqual(one('on', false))
})

test('a save that could not be read back reads the settings again', async () => {
  const { app, set, answer } = await open({}, (changes) => {
    const { state } = answer(changes) as SaveResult
    set(state!)
    return { state: null, applied: true }
  })
  await toggle(app, 'On').trigger('click')
  await flushPromises()
  expect(app.find('[data-notice]').text()).toContain('Saved: On')
  expect(toggle(app, 'On').attributes('aria-checked')).toBe('false')
})
