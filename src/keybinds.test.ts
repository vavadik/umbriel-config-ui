import type { ActionInfo } from '@/bindings/ActionInfo'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import { buttonIn, clearMocks, click, MAIN, makeFile, NOCTALIA, openApp, outside, type Options } from '@/test/app'
import { defaultValues, makeState, makeTree } from '@/test/state'
import { emit } from '@tauri-apps/api/event'
import { enableAutoUnmount, flushPromises, type VueWrapper } from '@vue/test-utils'

afterEach(clearMocks)
enableAutoUnmount(afterEach)

const actions: ActionInfo[] = [
  { name: 'spawn', group: 'Apps', arguments: '<cmd...>', description: 'Run a command' },
  { name: 'window-close', group: 'Windows', arguments: '', description: 'Close the focused window' },
  { name: 'overview-toggle', group: 'Overview', arguments: '', description: 'Show or hide the overview' },
]

type Bind = [chord: string, value: JsonValue, file?: string]

async function open(binds: Bind[], options: Options = {}) {
  const values = { ...defaultValues(), keybinds: Object.fromEntries(binds) }
  const origins = binds.map(([chord, , file]) => ({ path: ['keybinds', chord], file: file ?? MAIN, line: 1, also_in: [] }))
  const state = makeState({ values, tree: makeTree({ files: [NOCTALIA, MAIN].map(makeFile), origins }) })
  const opened = await openApp(state, {
    section: 'Keybinds',
    answer: (command) => (command === 'list_actions' ? actions : undefined),
    ...options,
  })
  await flushPromises()
  return opened
}

const rows = (app: VueWrapper) => app.findAll('[data-keybind]').map((row) => row.attributes('data-keybind'))
const row = (app: VueWrapper, chord: string) => app.get(`[data-keybind="${chord}"]`)
const draft = (app: VueWrapper) => app.get('[data-draft]')
const canAdd = (app: VueWrapper) => buttonIn(draft(app), 'Add').attributes('disabled') === undefined

async function press(within: Pick<VueWrapper, 'findAll'>, name: string) {
  await buttonIn(within, name).trigger('click')
  await flushPromises()
}

async function expand(app: VueWrapper, chord: string) {
  await row(app, chord).get('[aria-expanded]').trigger('click')
  await flushPromises()
}

async function type(within: Pick<VueWrapper, 'get'>, label: string, text: string) {
  const input = within.get<HTMLInputElement>(`input[aria-label="${label}"]`)
  await input.setValue(text)
  await input.trigger('blur')
  await flushPromises()
}

async function choose(within: Pick<VueWrapper, 'findAll'>, label: string, option: string) {
  await press(within, label)
  await click(outside(option, '[role=option]'))
}

async function menu(app: VueWrapper, chord: string, item: string) {
  await buttonIn(app, `Actions for ${chord}`).trigger('keydown', { key: 'Enter' })
  await flushPromises()
  await click(outside(item, '[role=menuitem]'))
}

test('a row says what the keys do', async () => {
  const { app } = await open([
    ['Mod+Return', { action: 'spawn foot', allow_when_locked: true }],
    ['Mod+Q', 'window-close'],
  ])
  const text = row(app, 'Mod+Return').text()
  expect(row(app, 'Mod+Return').findAll('kbd').map((key) => key.text())).toEqual(['Mod', 'Return'])
  expect(text).toContain('foot')
  expect(text).toContain('Works when locked')
  expect(text).toContain('config.toml')
  expect(row(app, 'Mod+Q').text()).toContain('Close the focused window')
  expect(app.findAll('main h3').map((title) => title.text())).toEqual(['Apps', 'Windows'])
})

test.each([
  ['mod+q', ['Mod+Q']],
  ['window-close', ['Mod+Q']],
  ['focused', ['Mod+Q']],
  ['FOOT', ['Mod+Return']],
  ['nothing like this', []],
])('the filter "%s" finds %s', async (text, found) => {
  const { app } = await open([['Mod+Return', 'spawn foot'], ['Mod+Q', 'window-close']])
  await app.get('input[aria-label="Filter keybinds"]').setValue(text)
  expect(rows(app)).toEqual(found)
})

test('the search of the app knows what actions do', async () => {
  const { app } = await open([['Mod+Return', 'spawn foot'], ['Mod+Q', 'window-close']])
  await app.get('input[type=search]').setValue('close focused')
  await flushPromises()
  expect(app.get('main').text()).toContain('Mod+Q')
  expect(app.get('main').text()).not.toContain('Mod+Return')
})

test('pressing keys finds their keybind in any spelling, also in submaps', async () => {
  const { app } = await open([['logo+q', 'window-close'], ['submap[x],Mod+Q', 'window-close'], ['Mod+W', 'window-close']])
  await press(app, 'Find by pressing')
  await emit('recording-ended', 'Super+Q')
  await flushPromises()
  expect(rows(app)).toEqual(['logo+q', 'submap[x],Mod+Q'])
  await press(app, 'Show all')
  expect(rows(app)).toHaveLength(3)
})

test('pressing free keys offers to add them', async () => {
  const { app } = await open([['Mod+Q', 'window-close']])
  await press(app, 'Find by pressing')
  await emit('recording-ended', 'Super+J')
  await flushPromises()
  expect(rows(app)).toEqual([])
  await press(app, 'Add Mod+J')
  expect(draft(app).get<HTMLInputElement>('input[aria-label=Keys]').element.value).toBe('Mod+J')
})

test('two spellings of the same keys are both marked', async () => {
  const { app } = await open([['Ctrl+B', 'window-close'], ['Control+B', 'overview-toggle']])
  expect(row(app, 'Ctrl+B').text()).toContain('Used instead of Control+B')
  expect(row(app, 'Control+B').text()).toContain('Not in use')
})

test('a new keybind needs free keys and an action', async () => {
  const { app, saves } = await open([['Mod+Q', 'window-close']])
  await press(app, 'Add keybind')
  await type(draft(app), 'Keys', 'super+q')
  await choose(draft(app), 'Action', 'overview-toggle')
  expect(canAdd(app)).toBe(false)
  expect(draft(app).get('[role=alert]').text()).toContain('Close the focused window')
  await type(draft(app), 'Keys', 'Mod+O')
  expect(draft(app).find('[role=alert]').exists()).toBe(false)
  await press(draft(app), 'Add')
  expect(saves).toEqual([{ kind: 'name', value: { kind: 'add', path: ['keybinds', 'Mod+O'], value: 'overview-toggle' } }])
  expect(app.find('[data-draft]').exists()).toBe(false)
  expect(rows(app)).toContain('Mod+O')
})

test('Show it opens the keybind that has the keys', async () => {
  const { app } = await open([['Mod+Q', 'window-close']])
  await app.get('input[aria-label="Filter keybinds"]').setValue('zzz')
  await press(app, 'Add keybind')
  await type(draft(app), 'Keys', 'Mod+Q')
  await press(draft(app), 'Show it')
  expect(row(app, 'Mod+Q').get('[aria-expanded]').attributes('aria-expanded')).toBe('true')
})

test('keys that are turned off are free and keep their spelling', async () => {
  const { app, saves } = await open([['Super+Q', 'unbind']])
  await press(app, 'Add keybind')
  await type(draft(app), 'Keys', 'Mod+Q')
  await choose(draft(app), 'Action', 'overview-toggle')
  await press(draft(app), 'Add')
  expect(saves).toEqual([{ kind: 'name', value: { kind: 'add', path: ['keybinds', 'Super+Q'], value: 'overview-toggle' } }])
})

test('other keys rename the keybind, which stays open', async () => {
  const { app, saves } = await open([['Mod+Q', 'window-close'], ['Mod+W', 'overview-toggle']])
  await expand(app, 'Mod+Q')
  await type(row(app, 'Mod+Q'), 'Keys', 'Mod+W')
  expect(saves).toEqual([])
  expect(row(app, 'Mod+Q').get('[role=alert]').text()).toContain('Show or hide the overview')
  await type(row(app, 'Mod+Q'), 'Keys', 'Mod+E')
  expect(saves).toEqual([{ kind: 'name', value: { kind: 'rename', path: ['keybinds', 'Mod+Q'], to: 'Mod+E' } }])
  expect(row(app, 'Mod+E').find('input[aria-label=Keys]').exists()).toBe(true)
})

test('an option makes a table, and without it the keybind is plain again', async () => {
  const { app, saves } = await open([['Mod+Q', 'window-close']])
  await expand(app, 'Mod+Q')
  const toggle = () => row(app, 'Mod+Q').get('[role=switch][aria-label="Repeat while held"]').trigger('click').then(flushPromises)
  await toggle()
  await toggle()
  expect(saves.map(({ value }) => value)).toEqual([
    [{ path: ['keybinds', 'Mod+Q'], action: { kind: 'set', value: { action: 'window-close', repeat: false } } }],
    [{ path: ['keybinds', 'Mod+Q'], action: { kind: 'set', value: 'window-close' } }],
  ])
})

test.each([['Mod+WheelUp', false], ['Mod', false], ['Mod+Q', true]])('%s with an action for its release: %s', async (chord, has) => {
  const { app } = await open([[chord, 'window-close']])
  await expand(app, chord)
  expect(row(app, chord).findAll('button').some((button) => button.attributes('aria-label') === 'When released')).toBe(has)
})

test('deleting offers Undo', async () => {
  const { app, saves } = await open([['Mod+Q', 'window-close']])
  await menu(app, 'Mod+Q', 'Delete')
  expect(saves).toEqual([{ kind: 'name', value: { kind: 'remove', path: ['keybinds', 'Mod+Q'] } }])
  expect(buttonIn(app.get('[data-notice]'), 'Undo')).toBeDefined()
})

test("Noctalia's keybinds can be turned off, but not changed", async () => {
  const { app, saves } = await open([['Mod+Q', 'window-close', NOCTALIA]])
  await expand(app, 'Mod+Q')
  expect(row(app, 'Mod+Q').get('input[aria-label=Keys]').attributes('disabled')).toBeDefined()
  expect(row(app, 'Mod+Q').text()).toContain('Noctalia sets this')
  await menu(app, 'Mod+Q', 'Turn off')
  expect(saves).toEqual([{ kind: 'name', value: { kind: 'remove', path: ['keybinds', 'Mod+Q'] } }])
})

test('what is turned off has its own group and can come back', async () => {
  const { app, saves } = await open([['Mod+Q', 'unbind'], ['Mod+W', 'window-close']])
  expect(app.findAll('main h3').map((title) => title.text())).toEqual(['Windows', 'Turned off'])
  await press(row(app, 'Mod+Q'), 'Remove line')
  expect(saves).toEqual([{ kind: 'name', value: { kind: 'remove', path: ['keybinds', 'Mod+Q'] } }])
})

test('a refused change is shown at its keybind', async () => {
  const { app } = await open([['Mod+Q', 'window-close']], {
    onSave: () => { throw { code: 'name_read_only', params: { name: 'Mod+Q', file: MAIN } } },
  })
  await menu(app, 'Mod+Q', 'Delete')
  expect(row(app, 'Mod+Q').find('[role=alert]').exists()).toBe(true)
})

test('only the open keybind has a form', async () => {
  const binds = Array.from({ length: 200 }, (_, index): Bind => [`Mod+F${index}`, 'window-close'])
  const { app } = await open(binds)
  expect(app.findAll('main input')).toHaveLength(1)
  await expand(app, 'Mod+F7')
  await expand(app, 'Mod+F8')
  expect(app.findAll('input[aria-label=Keys]')).toHaveLength(1)
})

test('new keys stay in their submap', async () => {
  const { app, saves } = await open([['submap[resize],H', 'window-close']])
  const chord = 'submap[resize],H'
  await expand(app, chord)
  await press(row(app, chord), 'Record')
  await emit('recording-ended', 'L')
  await flushPromises()
  expect(saves).toEqual([
    { kind: 'name', value: { kind: 'rename', path: ['keybinds', chord], to: 'submap[resize],L' } },
  ])
})

test('the keyboard comes back when the dialog goes away while it starts', async () => {
  const commands: string[] = []
  let start = () => {}
  const { app } = await open([['Mod+Q', 'window-close']], {
    answer: (command) => {
      if (command === 'list_actions') return actions
      if (command.endsWith('_recording')) commands.push(command)
      if (command === 'start_recording') return new Promise((resolve) => (start = () => resolve(null)))
      if (command === 'stop_recording') return null
    },
  })
  await expand(app, 'Mod+Q')
  await press(row(app, 'Mod+Q'), 'Record')
  app.unmount()
  await flushPromises()
  const before = commands.length
  start()
  await flushPromises()
  expect(commands.slice(before)).toEqual(['stop_recording'])
})
