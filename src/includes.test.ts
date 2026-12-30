import type { AppMessage } from '@/bindings/AppMessage'
import type { ConfigFile } from '@/bindings/ConfigFile'
import type { ConfigState } from '@/bindings/ConfigState'
import type { IncludeLine } from '@/bindings/IncludeLine'
import type { Preview } from '@/bindings/Preview'
import type { SaveResult } from '@/bindings/SaveResult'
import { clearMocks, click, MAIN, openApp, stateWith } from '@/test/app'
import { makeTree } from '@/test/state'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'

afterEach(clearMocks)
enableAutoUnmount(afterEach)

const PREVIEW: Preview = {
  id: 1,
  files: [{ path: MAIN, kind: 'changed' }],
  values: [{ path: ['appearance', 'corner_radius'], before: 10, after: 3 }],
  lists: [],
  commands: [{ kind: 'command', path: ['keybinds', 'Mod+A'], entry: null, text: 'spawn a' }],
  skipped: [],
  warnings: [],
  errors: [],
  no_keybinds: false,
  needs_trial: false,
}

const file = (path: string, change: Partial<ConfigFile> = {}): ConfigFile => ({
  path, owner: 'user', optional: false, exists: true, read_only: null, ...change,
})
const line = (raw: string, optional = false, from = MAIN): IncludeLine => ({ from, to: `/c/${raw}`, raw, optional })

const TREE = makeTree({
  files: [
    file('/c/a.toml'),
    file('/c/b.toml'),
    file('/c/deep.toml'),
    file('/c/c.toml'),
    file('/c/umbriel-settings/index.toml', { owner: 'app', optional: true }),
    file('/c/noctalia.toml', { owner: 'noctalia', optional: true, read_only: 'noctalia' }),
    file('/c/x.toml'),
    file(MAIN),
  ],
  includes: [
    line('a.toml'), line('b.toml'), line('c.toml'), line('deep.toml', false, '/c/c.toml'),
    line('umbriel-settings/index.toml', true), line('noctalia.toml', true), line('x.toml', false, '/c/noctalia.toml'),
  ],
})

type Answer = Partial<Preview> | AppMessage

async function open({ answers = [{}] as Answer[], apply = null as AppMessage | null, state = {} as Partial<ConfigState>, chosen = '/c/new.toml' as string | null } = {}) {
  const asked: [string, unknown][] = []
  let count = 0
  const opened = await openApp(stateWith([], { tree: TREE, config_path: MAIN, ...state }), {
    section: 'Files & Backups',
    answer: (command, payload) => {
      if (command === 'list_backups') return []
      if (!['choose_file', 'preview_includes', 'apply_import'].includes(command)) return undefined
      asked.push([command, payload])
      if (command === 'choose_file') return chosen
      if (command === 'preview_includes') {
        const answer = answers[Math.min(count++, answers.length - 1)]!
        return 'code' in answer ? Promise.reject(answer) : { ...PREVIEW, id: count, ...answer }
      }
      if (apply) return Promise.reject(apply)
      const value: SaveResult = { state: { ...opened.current(), undo: { kind: 'includes' } }, applied: true }
      return { kind: 'saved', value }
    },
  })
  const { app } = opened
  const calls = (name: string) => asked.filter(([command]) => command === name).map(([, payload]) => payload)
  const menu = (path: string) => app.find(`button[aria-label="Change ${path}"]`)
  const items = () => [...document.querySelectorAll<HTMLElement>('[role=menuitem]')]
  async function openMenu(path: string) {
    await menu(path).trigger('keydown', { key: 'Enter' })
    await flushPromises()
    return items()
  }
  async function choose(path: string, name: string) {
    await click((await openMenu(path)).find((item) => item.textContent!.trim() === name)!)
    await flushPromises()
  }
  return { ...opened, calls, menu, openMenu, choose }
}

const dialog = () => document.querySelector<HTMLElement>('[role=dialog]')
const text = () => dialog()!.textContent!.replace(/\s+/g, ' ')
const press = (name: string) =>
  click([...dialog()!.querySelectorAll('button')].find((button) => button.textContent!.trim() === name)!)

test('included files can be moved and removed', async () => {
  const { openMenu, menu } = await open()
  const items = await openMenu('/c/a.toml')
  expect(items.map((item) => item.textContent!.trim())).toEqual(['Move up', 'Move down', 'Remove from config'])
  expect(items.map((item) => item.hasAttribute('data-disabled'))).toEqual([true, false, false])
  expect(menu(MAIN).exists()).toBe(false)
  // Without it, nothing that the app saved would be used.
  expect(menu('/c/umbriel-settings/index.toml').exists()).toBe(false)
  expect(menu('/c/noctalia.toml').exists()).toBe(true)
})

test.each([
  ['/c/b.toml', 'Move up', { kind: 'move', from: MAIN, raw: 'b.toml', before: 'a.toml' }],
  ['/c/a.toml', 'Move down', { kind: 'move', from: MAIN, raw: 'a.toml', before: 'c.toml' }],
  ['/c/b.toml', 'Move down', { kind: 'move', from: MAIN, raw: 'b.toml', before: null }],
  ['/c/deep.toml', 'Remove from config', { kind: 'remove', from: '/c/c.toml', raw: 'deep.toml' }],
])('%s: %s', async (path, name, change) => {
  const { app, choose, calls } = await open()
  await choose(path, name)
  expect(calls('preview_includes')).toEqual([{ change }])
  expect(text()).toContain('Change included files')
  expect(text()).toMatch(/spawn a.*Corner radius.*10.*3/)
  expect(calls('apply_import')).toEqual([])
  await press('Apply')
  expect(calls('apply_import')).toEqual([{ preview: 1 }])
  expect(dialog()).toBeNull()
  expect(app.get('[data-notice]').text()).toContain('the included files')
})

test('a file of a file that the app does not change says why it stays', async () => {
  const { app, menu } = await open()
  expect(menu('/c/x.toml').exists()).toBe(false)
  const row = app.findAll('[data-file]').find((row) => row.text().includes('/c/x.toml'))!
  expect(row.text()).toContain('/c/noctalia.toml')
})

test('removing the file of Noctalia says that it comes back', async () => {
  const { choose } = await open()
  await choose('/c/noctalia.toml', 'Remove from config')
  expect(text()).toContain('Noctalia')
})

test('adds a file', async () => {
  const { app, calls } = await open()
  const add = () => app.findAll('main button').find((button) => button.text() === 'Add a file...')!
  await add().trigger('click')
  await flushPromises()
  expect(calls('choose_file')).toEqual([{ title: 'Choose a config file', current: MAIN }])
  expect(calls('preview_includes')).toEqual([{ change: { kind: 'add', path: '/c/new.toml' } }])
  await press('Apply')
  expect(calls('apply_import')).toHaveLength(1)
})

test('a file that can not be added says why', async () => {
  const { app, calls } = await open({ answers: [{ code: 'include_known', params: { file: '/c/new.toml' } }] })
  await app.findAll('main button').find((button) => button.text() === 'Add a file...')!.trigger('click')
  await flushPromises()
  expect(dialog()!.querySelector('[role=alert]')!.textContent).toContain('/c/new.toml')
  expect(calls('apply_import')).toEqual([])
})

test('choosing no file changes nothing', async () => {
  const { app, calls } = await open({ chosen: null })
  await app.findAll('main button').find((button) => button.text() === 'Add a file...')!.trigger('click')
  await flushPromises()
  expect([calls('preview_includes'), dialog()]).toEqual([[], null])
})

test('compares again when the files changed meanwhile', async () => {
  const { choose, calls } = await open({ apply: { code: 'import_changed', params: { file: MAIN } } })
  await choose('/c/a.toml', 'Remove from config')
  await press('Apply')
  await flushPromises()
  expect(calls('preview_includes')).toHaveLength(2)
  expect(text()).toContain('was edited')
})

test("Umbriel's packaged config stays as it is", async () => {
  const { app, menu } = await open({ state: { is_user_config: false } })
  expect(menu('/c/a.toml').exists()).toBe(false)
  expect(app.findAll('main button').some((button) => button.text() === 'Add a file...')).toBe(false)
})
