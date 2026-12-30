import type { AppMessage } from '@/bindings/AppMessage'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import type { Request } from '@/bindings/Request'
import { useConfigStore } from '@/stores/config'
import {
  buttonIn, clearMocks, click, fill, makeEntries, MAIN, NOCTALIA, openApp, outside, RULES, stateWith,
} from '@/test/app'
import { emit } from '@tauri-apps/api/event'
import { enableAutoUnmount, flushPromises, type VueWrapper } from '@vue/test-utils'

afterEach(clearMocks)
enableAutoUnmount(afterEach)

const LIST = ['window_rule']
const rules = (...entries: [string, JsonValue][]) => stateWith(makeEntries(LIST, entries))
const three = () =>
  rules([RULES, { name: 'One', blur: true }], [RULES, { name: 'Two', opacity: 0.5 }], [MAIN, { name: 'Three', opacity: 0.9 }])
const section = 'Window Rules'
const cards = (app: VueWrapper) => app.findAll('[data-entry-card]')
const titles = (app: VueWrapper) => cards(app).map((card) => card.get('[data-slot=collapsible-trigger]').text().replace(/( →|: ).*/, ''))

async function toggle(app: VueWrapper, index: number) {
  await cards(app)[index]!.get('[data-slot=collapsible-trigger]').trigger('click')
  await flushPromises()
}

async function menu(app: VueWrapper, index: number, item: string) {
  const trigger = cards(app)[index]!.get('[aria-haspopup=menu]')
  await trigger.trigger('keydown', { key: 'Enter' })
  await flushPromises()
  await click(outside(item, '[role=menuitem]'))
}

async function addSetting(app: VueWrapper, name: string, button = 'Add a setting') {
  await buttonIn(app.get('main'), button).trigger('click')
  await flushPromises()
  await click(outside(name, '[role=option]'))
}

const edit = (request?: Request) =>
  request?.kind === 'list' && request.value.kind === 'edit' ? request.value : undefined

test('entries are listed in the order they apply', async () => {
  const { app } = await openApp(
    rules([RULES, { name: 'One' }], [NOCTALIA, { name: 'Two', blur: true }], [MAIN, { name: 'Three' }]),
    { section },
  )
  expect(titles(app)).toEqual(['One', 'Two', 'Three'])
  expect(cards(app).map((card) => card.text())).toEqual([
    expect.stringContaining('rules.toml'),
    expect.stringContaining('Set by Noctalia'),
    expect.stringContaining('config.toml'),
  ])
  await toggle(app, 1)
  expect(cards(app)[1]!.findAll('input, [role=combobox]').every((field) => field.attributes('disabled') !== undefined)).toBe(true)
  expect(cards(app)[1]!.text()).not.toContain('Add a setting')
})

test('an entry shows only what it sets, and offers the rest', async () => {
  const { app, saves } = await openApp(three(), { section })
  await toggle(app, 0)
  expect(cards(app)[0]!.findAll('[data-setting]')).toHaveLength(1)
  await buttonIn(app.get('main'), 'Add a setting').trigger('click')
  await flushPromises()
  const options = () => [...document.querySelectorAll('[role=option]')].map((option) => option.textContent!)
  expect(options().length).toBeGreaterThan(20)
  expect(options().some((text) => text.trim() === 'Blur')).toBe(false)
  const search = document.querySelector<HTMLInputElement>('[data-slot=popover-content] input')!
  search.value = 'opacity'
  search.dispatchEvent(new Event('input'))
  await flushPromises()
  expect(options().every((text) => /opacity/i.test(text))).toBe(true)

  // Choosing one saves nothing yet; its first value does.
  await click(outside('Opacity', '[role=option]'))
  expect(saves).toEqual([])
  await fill(app, 'Opacity', '0.7')
  expect(edit(saves[0])).toEqual({
    kind: 'edit',
    entry: { file: RULES, list: LIST, index: 0, was: { name: 'One', blur: true } },
    changes: [{ path: ['opacity'], action: { kind: 'set', value: 0.7 } }],
  })
  // Taking one away again.
  const row = cards(app)[0]!.findAll('[data-setting]').find((row) => row.text().includes('Opacity'))!
  await buttonIn(row, 'Remove').trigger('click')
  await flushPromises()
  expect(edit(saves[1])!.changes).toEqual([{ path: ['opacity'], action: { kind: 'reset' } }])
  expect(cards(app)[0]!.findAll('[data-setting]')).toHaveLength(1)
})

test('a draft writes nothing until Add', async () => {
  const { app, saves } = await openApp(three(), { section })
  await buttonIn(app, 'Add window rule').trigger('click')
  await addSetting(app, 'Opacity')
  await fill(app, 'Opacity', '0.4')
  expect(saves).toEqual([])
  await buttonIn(app.get('[data-draft]'), 'Cancel').trigger('click')
  expect(app.find('[data-draft]').exists()).toBe(false)

  await buttonIn(app, 'Add window rule').trigger('click')
  await addSetting(app, 'Opacity')
  await fill(app, 'Opacity', '0.4')
  await addSetting(app, 'App ID', 'Add a condition')
  await buttonIn(app.get('[data-draft]'), 'Add').trigger('click')
  await fill(app, 'App ID: new entry', '^a$')
  // The first "Add" belongs to the list of patterns.
  await buttonIn(app.get('[data-draft-actions]'), 'Add').trigger('click')
  await flushPromises()
  const value = { opacity: 0.4, match: { app_id: '^a$' } }
  expect(saves).toEqual([{ kind: 'list', value: { kind: 'add', list: LIST, value, after: null } }])
  expect(titles(app)).toEqual(['One', 'Two', 'Three', 'App ID ^a$'])
  expect(app.find('[data-draft]').exists()).toBe(false)
})

test('Add stays off until the required fields are there', async () => {
  const { app, saves } = await openApp(stateWith([]), { section: 'Scratchpads' })
  await buttonIn(app, 'Add scratchpad').trigger('click')
  await flushPromises()
  const add = () => buttonIn(app.get('[data-draft-actions]'), 'Add')
  expect(add().attributes('disabled')).toBeDefined()
  expect(app.get('[data-draft]').text()).toContain('Still needed: Name')
  await fill(app, 'Name', 'notes')
  expect(add().attributes('disabled')).toBeUndefined()
  await add().trigger('click')
  await flushPromises()
  expect(saves).toHaveLength(1)
})

test('a refused draft stays open', async () => {
  const failure: AppMessage = { code: 'save_rejected', params: { detail: 'too odd', file: MAIN, line: '1' } }
  const { app } = await openApp(stateWith([]), {
    section: 'Scratchpads',
    onSave: () => {
      throw failure
    },
  })
  await buttonIn(app, 'Add scratchpad').trigger('click')
  await fill(app, 'Name', 'notes')
  await buttonIn(app.get('[data-draft-actions]'), 'Add').trigger('click')
  await flushPromises()
  expect(app.get('[data-draft] [role=alert]').text()).toContain('too odd')
  expect(app.get<HTMLInputElement>('[data-draft] input[aria-label=Name]').element.value).toBe('notes')
})

test('a draft survives leaving the section', async () => {
  const { app } = await openApp(stateWith([]), { section: 'Scratchpads' })
  await buttonIn(app, 'Add scratchpad').trigger('click')
  await fill(app, 'Name', 'notes')
  await buttonIn(app, 'Appearance').trigger('click')
  await buttonIn(app, 'Scratchpads').trigger('click')
  await flushPromises()
  expect(app.get<HTMLInputElement>('[data-draft] input[aria-label=Name]').element.value).toBe('notes')
})

test('closing with a draft asks first', async () => {
  const { app, calls } = await openApp(stateWith([]), { section: 'Scratchpads' })
  const closed = () => calls.filter((call) => call.endsWith('|destroy')).length
  await buttonIn(app, 'Add scratchpad').trigger('click')
  await emit('tauri://close-requested')
  await flushPromises()
  expect(closed()).toBe(0)
  expect(document.activeElement?.textContent?.trim()).toBe('Keep editing')
  await click(outside('Keep editing'))
  expect(closed()).toBe(0)
  expect(app.find('[data-draft]').exists()).toBe(true)
  await emit('tauri://close-requested')
  await flushPromises()
  await click(outside('Discard and close'))
  expect(closed()).toBe(1)
})

test('closing waits for a save that is on its way', async () => {
  let finish = () => {}
  const { app, calls } = await openApp(three(), {
    section,
    onSave: () => new Promise<void>((resolve) => (finish = resolve)),
  })
  await toggle(app, 1)
  await fill(app, 'Opacity', '0.7')
  await emit('tauri://close-requested')
  await flushPromises()
  expect(calls.some((call) => call.endsWith('|destroy'))).toBe(false)
  finish()
  await flushPromises()
  expect(calls.some((call) => call.endsWith('|destroy'))).toBe(true)
})

test('switching a workspace from name to index is one request', async () => {
  const { app, saves } = await openApp(stateWith(makeEntries(['workspace'], [[MAIN, { name: 'mail' }]])), {
    section: 'Workspaces',
  })
  await toggle(app, 0)
  await cards(app)[0]!.get('[role=combobox]').trigger('keydown', { key: 'Enter' })
  await flushPromises()
  await click(outside('Position', '[role=option]'))
  const option = [...document.querySelectorAll<HTMLElement>('[role=option]')].find((option) => option.textContent!.trim() === 'Position')
  option?.dispatchEvent(new PointerEvent('pointerup', { bubbles: true }))
  await flushPromises()
  expect(saves).toEqual([])
  await fill(app, 'Workspace', '3')
  expect(edit(saves[0])!.changes).toEqual([
    { path: ['name'], action: { kind: 'reset' } },
    { path: ['index'], action: { kind: 'set', value: 3 } },
  ])
})

test('quick edits land on the right entry', async () => {
  const waiting: (() => void)[] = []
  const { app, saves, current } = await openApp(three(), {
    section,
    onSave: () => new Promise<void>((resolve) => waiting.push(resolve)),
  })
  const next = async () => {
    waiting.shift()!()
    await flushPromises()
  }
  await toggle(app, 1)
  await fill(app, 'Opacity', '0.6')
  await addSetting(app, 'Corner radius')
  await fill(app, 'Corner radius', '9')
  await menu(app, 0, 'Delete')
  expect(saves).toHaveLength(1)
  await next()
  expect(edit(saves[1])!.entry).toEqual({ file: RULES, list: LIST, index: 1, was: { name: 'Two', opacity: 0.6 } })
  await next()
  expect(saves[2]).toMatchObject({ kind: 'list', value: { kind: 'remove', entry: { index: 0, was: { name: 'One' } } } })
  // Nothing else can start on this list while the entries move up.
  expect(app.find('main [aria-haspopup=menu]').exists()).toBe(false)
  await next()
  expect(current().tree!.entries.map((entry) => entry.value)).toEqual([
    { name: 'Two', opacity: 0.6, corner_radius: 9 },
    { name: 'Three', opacity: 0.9 },
  ])
  expect(titles(app)).toEqual(['Two', 'Three'])
  // The open one is still the open one.
  expect(cards(app)[0]!.findAll('[data-setting]')).toHaveLength(2)
  expect(cards(app)[1]!.findAll('[data-setting]')).toHaveLength(0)
})

test('an edit is refused when the list changed outside, and the list is read again', async () => {
  const { app, set, calls } = await openApp(three(), { section })
  await toggle(app, 1)
  set(rules([RULES, { name: 'New' }], [RULES, { name: 'Two', opacity: 0.4 }]))
  const loads = calls.filter((call) => call === 'load_config').length
  await fill(app, 'Opacity', '0.6')
  expect(app.get('[data-notice]').text()).toContain('The list has changed')
  expect(calls.filter((call) => call === 'load_config')).toHaveLength(loads + 1)
  expect(titles(app)).toEqual(['New', 'Two'])
})

test('entries move with the menu', async () => {
  const { app, saves } = await openApp(three(), { section })
  await menu(app, 1, 'Move up')
  expect(titles(app)).toEqual(['Two', 'One', 'Three'])
  // Into the next file.
  await menu(app, 1, 'Move down')
  expect(saves[1]).toMatchObject({ value: { kind: 'move', entry: { file: RULES, index: 1 }, beside: { file: MAIN, index: 0 }, below: true } })
  expect(titles(app)).toEqual(['Two', 'Three', 'One'])
})

test('entries move by dragging, and say when they change files', async () => {
  const { app, saves } = await openApp(three(), { section })
  cards(app).forEach((card, index) => {
    card.element.getBoundingClientRect = () => new DOMRect(0, index * 50, 400, 50)
  })
  const handle = buttonIn(cards(app)[0]!, 'Drag One')
  const at = (clientY: number) => ({ clientY, pointerId: 1, button: 0 })
  await handle.trigger('pointerdown', at(20))
  await handle.trigger('pointermove', at(90))
  expect(app.get('main').text()).not.toContain('Moves to')
  await handle.trigger('pointermove', at(140))
  expect(app.get('main').text()).toContain('Moves to config.toml')
  expect(saves).toEqual([])
  await handle.trigger('pointerup', at(140))
  await flushPromises()
  expect(titles(app)).toEqual(['Two', 'Three', 'One'])
})

test('a list that changes during a drag stays as it is', async () => {
  const start = three()
  const { app, saves, set } = await openApp(start, { section })
  cards(app).forEach((card, index) => {
    card.element.getBoundingClientRect = () => new DOMRect(0, index * 50, 400, 50)
  })
  const at = (clientY: number) => ({ clientY, pointerId: 1, button: 0 })
  await buttonIn(cards(app)[0]!, 'Drag One').trigger('pointerdown', at(20))
  await buttonIn(cards(app)[0]!, 'Drag One').trigger('pointermove', at(90))
  // Read again, with nothing new in it.
  set(structuredClone(start))
  await useConfigStore().load()
  await flushPromises()
  expect(app.find('[data-entry-card].opacity-50').exists()).toBe(true)
  // Someone else removed the first rule.
  const tree = structuredClone(start.tree!)
  tree.entries = tree.entries.slice(1).map((entry) => ({ ...entry, index: entry.file === RULES ? entry.index - 1 : entry.index }))
  set({ ...start, tree })
  await useConfigStore().load()
  await flushPromises()
  expect(app.find('[data-entry-card].opacity-50').exists()).toBe(false)
  await buttonIn(cards(app)[0]!, 'Drag Two').trigger('pointerup', at(90))
  await flushPromises()
  expect(saves).toEqual([])
})

test('deleting offers Undo, without a question first', async () => {
  const { app, calls } = await openApp(three(), { section })
  await menu(app, 0, 'Delete')
  expect(titles(app)).toEqual(['Two', 'Three'])
  expect(app.get('[data-notice]').text()).toContain('Window rule')
  await buttonIn(app.get('[data-notice]'), 'Undo').trigger('click')
  expect(calls).toContain('undo_save')
})

test('duplicating starts a draft below the original', async () => {
  const { app, saves } = await openApp(three(), { section })
  await menu(app, 0, 'Duplicate')
  expect(saves).toEqual([])
  await buttonIn(app.get('[data-draft-actions]'), 'Add').trigger('click')
  await flushPromises()
  await click(outside('Apply to every window'))
  await flushPromises()
  const was = { name: 'One', blur: true }
  expect(saves[0]).toEqual({
    kind: 'list',
    value: { kind: 'add', list: LIST, value: was, after: { file: RULES, list: LIST, index: 0, was } },
  })
})

test('a list Umbriel sees differently has a Reload button and nothing to change', async () => {
  const { app, calls } = await openApp({ ...three(), mismatched_lists: [LIST] }, { section })
  expect(app.find('main [aria-haspopup=menu]').exists()).toBe(false)
  expect(app.get('main').text()).not.toContain('Add window rule')
  await toggle(app, 1)
  expect(app.get('main input').attributes('disabled')).toBeDefined()
  await buttonIn(app.get('main'), 'Reload').trigger('click')
  await flushPromises()
  expect(calls.filter((call) => call === 'load_config')).toHaveLength(2)
})

test('a list on one line says to edit it by hand', async () => {
  const state = three()
  state.tree!.entries = state.tree!.entries.map((entry) => ({ ...entry, inline: entry.file === MAIN }))
  const { app } = await openApp(state, { section })
  await toggle(app, 2)
  expect(cards(app)[2]!.text()).toContain('on one line')
  expect(cards(app)[2]!.get('input').attributes('disabled')).toBeDefined()
})

test('passes are a list inside their preset', async () => {
  const list = ['effects', 'preset', 'lines', 'passes']
  const state = stateWith(makeEntries(list, [[MAIN, { shader: '/a.frag' }]]))
  state.values = { ...(state.values as object), effects: { preset: { lines: { kind: 'window', passes: [{ shader: '/a.frag' }] } } } }
  const { app, saves } = await openApp(state, { section: 'Effects' })
  await buttonIn(app, 'Add pass').trigger('click')
  const field = app.get('[data-draft] input[aria-label=Shader]')
  await field.setValue('/b.frag')
  await field.trigger('blur')
  await buttonIn(app.get('[data-draft-actions]'), 'Add').trigger('click')
  await flushPromises()
  expect(saves[0]).toMatchObject({ value: { kind: 'add', list, value: { shader: '/b.frag' } } })
})

test('undo names the list', async () => {
  const { app } = await openApp({ ...three(), undo: { kind: 'settings', paths: [LIST] } }, { section })
  await useConfigStore().undo()
  await flushPromises()
  expect(app.get('[data-notice]').text()).toContain('Window rule')
})

test('a copy follows its original until it is added', async () => {
  const { app, saves, current } = await openApp(three(), { section })
  await menu(app, 1, 'Duplicate')
  await toggle(app, 1)
  await fill(app, 'Opacity', '0.6')
  await menu(app, 0, 'Delete')
  await buttonIn(app.get('[data-draft-actions]'), 'Add').trigger('click')
  await flushPromises()
  await click(outside('Apply to every window'))
  await flushPromises()
  expect(saves.at(-1)).toMatchObject({ value: { kind: 'add', after: { index: 0, was: { name: 'Two', opacity: 0.6 } } } })
  expect(current().tree!.entries.map((entry) => entry.value)).toEqual([
    { name: 'Two', opacity: 0.6 }, { name: 'Two', opacity: 0.5 }, { name: 'Three', opacity: 0.9 },
  ])
})

test('an entry can move beside one that is just being edited', async () => {
  const waiting: (() => void)[] = []
  const { app, saves, current } = await openApp(three(), {
    section,
    onSave: () => new Promise<void>((resolve) => waiting.push(resolve)),
  })
  await toggle(app, 1)
  await fill(app, 'Opacity', '0.6')
  await menu(app, 0, 'Move down')
  waiting.shift()!()
  await flushPromises()
  expect(saves[1]).toMatchObject({ value: { kind: 'move', beside: { was: { name: 'Two', opacity: 0.6 } } } })
  waiting.shift()!()
  await flushPromises()
  expect(current().tree!.entries.map(({ value }) => Object(value).name)).toEqual(['Two', 'One', 'Three'])
})
