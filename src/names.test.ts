import type { AppMessage } from '@/bindings/AppMessage'
import type { ConfigFile } from '@/bindings/ConfigFile'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import {
  buttonIn, clearMocks, click, MAIN, makeEntries, makeFile, NOCTALIA, openApp, outside, type Options,
} from '@/test/app'
import { defaultValues, makeState, makeTree, setValue } from '@/test/state'
import { enableAutoUnmount, flushPromises, type DOMWrapper, type VueWrapper } from '@vue/test-utils'

afterEach(clearMocks)
enableAutoUnmount(afterEach)

type Set = [path: string[], value: JsonValue, file?: string]

function open(section: string, set: Set[], options: Options = {}, more: Set[] = [], files: ConfigFile[] = [MAIN, NOCTALIA].map(makeFile)) {
  const values = defaultValues()
  for (const [path, value] of [...set, ...more]) setValue(values, path, value)
  const origins = set.map(([path, , file]) => ({ path, file: file ?? MAIN, line: 1, also_in: [] }))
  return openApp(makeState({ values, tree: makeTree({ files, origins }) }), { section, ...options })
}

const draft = (app: VueWrapper) => app.get('[data-draft]')
const field = (app: VueWrapper, label: string) => draft(app).get<HTMLInputElement>(`input[aria-label="${label}"]`)

async function type(input: Omit<DOMWrapper<HTMLInputElement>, 'exists'>, text: string) {
  await input.setValue(text)
  await input.trigger('blur')
  await flushPromises()
}

async function start(app: VueWrapper, name: string) {
  await buttonIn(app, name).trigger('click')
  await flushPromises()
}

async function add(app: VueWrapper) {
  await buttonIn(app.get('[data-draft-actions]'), 'Add').trigger('click')
  await flushPromises()
}

const canAdd = (app: VueWrapper) =>
  buttonIn(app.get('[data-draft-actions]'), 'Add').attributes('disabled') === undefined

async function choose(app: VueWrapper, label: string, option: string) {
  await buttonIn(draft(app), label).trigger('keydown', { key: 'Enter' })
  await flushPromises()
  const found = outside(option, '[role=option]')
  found.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
  await flushPromises()
}

async function menu(app: VueWrapper, name: string, item: string) {
  await buttonIn(app, `Actions for ${name}`).trigger('keydown', { key: 'Enter' })
  await flushPromises()
  await click(outside(item, '[role=menuitem]'))
}

const nameField = (app: VueWrapper) => app.get<HTMLInputElement>('main input[aria-label="New name"]')
const dialog = () => document.querySelector('[role=alertdialog]')

test.each([
  ['Advanced', ['Add variable']],
  ['Animation', ['Add curve', 'Add spring']],
  ['Effects', ['Add preset', 'Add pool']],
  ['Displays', ['Add display']],
  ['Keybinds', ['Add app shortcut']],
])('%s can get new entries', async (section, names) => {
  const { app } = await open(section, [])
  for (const name of names) expect(buttonIn(app, name).attributes('disabled')).toBeUndefined()
})

test('a variable has its name and value next to each other', async () => {
  const { app, saves } = await open('Advanced', [])
  await start(app, 'Add variable')
  expect(field(app, 'Name').element.closest('[data-line]')).toBe(field(app, 'Value').element.closest('[data-line]'))
  expect(canAdd(app)).toBe(false)
  await type(field(app, 'Name'), 'EDITOR')
  await type(field(app, 'Value'), 'vi')
  await add(app)
  expect(saves).toEqual([{ kind: 'name', value: { kind: 'add', path: ['environment', 'EDITOR'], value: 'vi' } }])
  expect(app.find('[data-draft]').exists()).toBe(false)
  expect(app.get('main').text()).toContain('EDITOR')
})

test('a taken name is explained and the draft stays', async () => {
  const { app } = await open('Advanced', [], {
    onSave: () => { throw { code: 'name_taken', params: { name: 'A' } } satisfies AppMessage },
  })
  await start(app, 'Add variable')
  await type(field(app, 'Name'), 'A')
  await type(field(app, 'Value'), 'x')
  await add(app)
  expect(draft(app).get('[role=alert]').text()).toContain('This name is taken')
  expect(field(app, 'Name').element.value).toBe('A')
})

test('a spring needs both numbers', async () => {
  const { app, saves } = await open('Animation', [])
  await start(app, 'Add spring')
  await type(field(app, 'Name'), 'jump')
  await type(field(app, 'Damping'), '1')
  expect(canAdd(app)).toBe(false)
  await type(field(app, 'Stiffness'), '900')
  await add(app)
  expect(saves).toEqual([
    { kind: 'name', value: { kind: 'add', path: ['animation', 'springs', 'jump'], value: { damping: 1, stiffness: 900 } } },
  ])
})

test('a new curve starts with a shape', async () => {
  const { app, saves } = await open('Animation', [])
  await start(app, 'Add curve')
  expect(canAdd(app)).toBe(false)
  await type(field(app, 'Name'), 'mine')
  await type(field(app, 'First point: X'), '0.1')
  await add(app)
  expect(saves).toEqual([
    { kind: 'name', value: { kind: 'add', path: ['animation', 'beziers', 'mine'], value: [0.1, 0.1, 0.25, 1] } },
  ])
})

test('a preset needs a kind and a shader', async () => {
  const { app, saves } = await open('Effects', [])
  await start(app, 'Add preset')
  await type(field(app, 'Name'), 'tint')
  await choose(app, 'Kind', 'window')
  expect(canAdd(app)).toBe(false)
  await type(field(app, 'Shader'), 'tint.glsl')
  await add(app)
  expect(saves).toEqual([
    { kind: 'name', value: { kind: 'add', path: ['effects', 'preset', 'tint'], value: { kind: 'window', shader: 'tint.glsl' } } },
  ])
})

test('a preset can have the shader of a first pass instead', async () => {
  const { app, saves } = await open('Effects', [])
  await start(app, 'Add preset')
  await type(field(app, 'Name'), 'tint')
  await choose(app, 'Kind', 'window')
  await buttonIn(draft(app), 'Add a setting').trigger('click')
  await flushPromises()
  await click(outside('Shader of the first pass', '[role=option]'))
  await type(field(app, 'Shader of the first pass'), 'a.glsl')
  await add(app)
  expect(saves[0]).toMatchObject({ value: { value: { kind: 'window', passes: [{ shader: 'a.glsl' }] } } })
})

test('a pool needs its kind and members', async () => {
  const { app } = await open('Effects', [])
  await start(app, 'Add pool')
  await type(field(app, 'Name'), 'some')
  await choose(app, 'Kind', 'border')
  expect(canAdd(app)).toBe(false)
})

test('a display is offered when it has no section, and is added empty', async () => {
  const displays = [
    { name: 'DP-1', config_name: 'DP-1', description: 'Acme Wide 1', modes: [] },
    { name: 'DP-2', config_name: null, description: 'Acme Tall 2', modes: [] },
  ]
  const { app, saves } = await open('Displays', [[['output', 'DP-1', 'scale'], 1]], {
    answer: (command) => (command === 'list_displays' ? displays : undefined),
  })
  await start(app, 'Add display')
  await buttonIn(draft(app), 'Name').trigger('click')
  await flushPromises()
  const options = [...document.querySelectorAll('[role=option]')].map((option) => option.textContent)
  expect(options).toEqual([expect.stringContaining('DP-2')])
  await click(outside('DP-2', '[role=option]'))
  expect(draft(app).text()).not.toContain('Scale')
  await add(app)
  expect(saves).toEqual([{ kind: 'name', value: { kind: 'add', path: ['output', 'DP-2'], value: {} } }])
})

test('an app shortcut has an app, a name and keys', async () => {
  const { app, saves } = await open('Keybinds', [])
  await start(app, 'Add app shortcut')
  await type(field(app, 'App ID'), 'org.a.B')
  await type(field(app, 'Shortcut'), 'talk')
  expect(canAdd(app)).toBe(false)
  await type(field(app, 'Keys'), 'Mod+M')
  await add(app)
  expect(saves).toEqual([
    { kind: 'name', value: { kind: 'add', path: ['global_shortcuts', 'org.a.B', 'talk'], value: 'Mod+M' } },
  ])
})

describe('renaming', () => {
  const variable: Set[] = [[['environment', 'OLD'], 'x']]

  test('Enter saves it', async () => {
    const { app, saves } = await open('Advanced', variable)
    await menu(app, 'OLD', 'Rename')
    expect(nameField(app).element.value).toBe('OLD')
    await nameField(app).setValue('NEW')
    await nameField(app).trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(saves).toEqual([{ kind: 'name', value: { kind: 'rename', path: ['environment', 'OLD'], to: 'NEW' } }])
    expect(app.find('main input[aria-label="New name"]').exists()).toBe(false)
  })

  test('Escape keeps the old one', async () => {
    const { app, saves } = await open('Advanced', variable)
    await menu(app, 'OLD', 'Rename')
    await nameField(app).setValue('NEW')
    await nameField(app).trigger('keydown', { key: 'Escape' })
    await flushPromises()
    expect(saves).toEqual([])
    expect(app.get('main').text()).toContain('OLD')
  })

  test('a refused name stays to be corrected', async () => {
    const { app } = await open('Advanced', variable, {
      onSave: () => { throw { code: 'name_taken', params: { name: 'B' } } satisfies AppMessage },
    })
    await menu(app, 'OLD', 'Rename')
    await nameField(app).setValue('B')
    await nameField(app).trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(nameField(app).element.value).toBe('B')
    expect(app.get('main [role=alert]').text()).toContain('This name is taken')
  })

  test('a connected display says what to do first', async () => {
    const { app } = await open('Displays', [[['output', 'DP-1', 'scale'], 1]], {
      onSave: () => { throw { code: 'display_in_use', params: { name: 'DP-1' } } satisfies AppMessage },
    })
    await menu(app, 'DP-1', 'Delete')
    await flushPromises()
    expect(app.get('main [role=alert]').text()).toContain('Reset those first')
  })
})

test('deleting removes it', async () => {
  const { app, saves } = await open('Effects', [[['effects', 'preset', 'glow', 'kind'], 'border']])
  await menu(app, 'glow', 'Delete')
  expect(saves).toEqual([{ kind: 'name', value: { kind: 'remove', path: ['effects', 'preset', 'glow'] } }])
})

test.each(['Rename', 'Delete'])('%s first shows where a name is used', async (item) => {
  const values = defaultValues()
  setValue(values, ['effects', 'preset', 'glow', 'kind'], 'border')
  setValue(values, ['effects', 'border'], 'glow')
  const tree = makeTree({
    files: [makeFile(MAIN)],
    origins: [{ path: ['effects', 'preset', 'glow', 'kind'], file: MAIN, line: 1, also_in: [] }],
    entries: makeEntries(['window_rule'], [[MAIN, { name: 'Browser', border_effect: 'glow' }]]),
  })
  const { app, saves } = await openApp(makeState({ values, tree }), { section: 'Effects' })
  await menu(app, 'glow', item)
  expect(dialog()?.textContent).toContain('glow is in use')
  const places = [...dialog()!.querySelectorAll('li')].map((place) => place.textContent!.trim())
  expect(places).toEqual(['Effects › Border effect', 'Window Rules › Browser › Border effect'])
  await click(outside('OK'))
  expect(dialog()).toBeNull()
  expect(saves).toEqual([])
})

test('names from read-only files have no menu', async () => {
  const { app } = await open(
    'Advanced', [[['environment', 'A'], 'x', NOCTALIA]], {}, [[['environment', 'B'], 'y']],
  )
  expect(app.get('main').text()).toContain('A')
  expect(app.find('[aria-label="Actions for A"]').exists()).toBe(false)
  expect(app.find('[aria-label="Actions for B"]').exists()).toBe(false)
})

test('an effect field offers effects of its kind, and any other text', async () => {
  const { app, saves } = await open('Effects', [
    [['effects', 'preset', 'glow', 'kind'], 'border'],
    [['effects', 'preset', 'tint', 'kind'], 'window'],
  ])
  const openMenu = async () => {
    await buttonIn(app, 'Border effect').trigger('click')
    await flushPromises()
  }
  await openMenu()
  const options = () => [...document.querySelectorAll('[role=option]')].map((option) => option.textContent!.trim())
  expect(options()).toEqual(['None', 'glow'])
  await click(outside('glow', '[role=option]'))
  expect(saves.at(-1)).toMatchObject({ value: [{ path: ['effects', 'border'], action: { kind: 'set', value: 'glow' } }] })
  await openMenu()
  const search = document.querySelector<HTMLInputElement>('[data-slot=popover-content] input')!
  search.value = 'new'
  search.dispatchEvent(new Event('input', { bubbles: true }))
  await flushPromises()
  expect(options()).toEqual(['Use “new”'])
  await click(outside('Use', '[role=option]'))
  expect(saves.at(-1)).toMatchObject({ value: [{ action: { kind: 'set', value: 'new' } }] })
})
