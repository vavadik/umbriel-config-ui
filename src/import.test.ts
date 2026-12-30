import type { AppMessage } from '@/bindings/AppMessage'
import type { ConfigState } from '@/bindings/ConfigState'
import type { ImportOffer } from '@/bindings/ImportOffer'
import type { Preview } from '@/bindings/Preview'
import type { SaveResult } from '@/bindings/SaveResult'
import { clearMocks, click, MAIN, openApp, outside, stateWith } from '@/test/app'
import { useConfigStore } from '@/stores/config'
import { mockIPC } from '@tauri-apps/api/mocks'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'

afterEach(clearMocks)
enableAutoUnmount(afterEach)

const PREVIEW: Preview = {
  id: 1,
  files: [{ path: MAIN, kind: 'changed' }],
  values: [{ path: ['appearance', 'corner_radius'], before: 10, after: 3 }],
  lists: [],
  commands: [],
  skipped: [],
  warnings: [],
  errors: [],
  no_keybinds: false,
  needs_trial: false,
}

const FILE: ImportOffer = {
  id: 5,
  manifest: { format: 1, app_version: '0.1.0', umbriel_version: '9.8', created: '2026-12-29T18-00-00Z', left_out: ['environment.TOKEN'] },
  sections: ['appearance', 'environment', 'output', 'window_rule'],
  can_add: true,
}

interface Given {
  offer?: ImportOffer
  /** One for each time it is asked; the last one stays. */
  previews?: (Partial<Preview> | AppMessage | Promise<Partial<Preview>>)[]
  apply?: () => unknown
  state?: Partial<ConfigState>
  restore?: boolean
}

async function open({ offer = FILE, previews = [{}], apply, state = {}, restore = false }: Given = {}) {
  const asked: [string, unknown][] = []
  let count = 0
  const opened = await openApp(stateWith([], state), {
    section: 'Files & Backups',
    answer: (command, payload) => {
      if (command === 'choose_file') return '/home/me/x.tar.gz'
      if (command === 'list_backups') return [{ id: 'b', created: '2026-12-29T18-00-00Z', is_first: true, files: [MAIN] }]
      if (!['open_source', 'preview_import', 'apply_import'].includes(command)) return undefined
      asked.push([command, payload])
      if (command === 'open_source') return offer
      if (command === 'preview_import') {
        const id = ++count
        return Promise.resolve(previews[Math.min(id, previews.length) - 1]!).then((answer) => {
          if ('code' in answer) throw answer
          return { ...PREVIEW, id, ...answer }
        })
      }
      return apply ? apply() : saved()
    },
  })
  const { app } = opened
  const saved = (): { kind: 'saved'; value: SaveResult } => ({
    kind: 'saved',
    value: { state: { ...opened.current(), undo: { kind: restore ? 'restore' : 'import' } }, applied: true },
  })
  const start = restore ? '[data-backup] button' : 'main button'
  await app.findAll(start).find((button) => /^(Import|Restore)/.test(button.text()))!.trigger('click')
  await flushPromises()
  const calls = (name: string) => asked.filter(([command]) => command === name).map(([, payload]) => payload)
  return { ...opened, calls }
}

const dialog = () => document.querySelector<HTMLElement>('[role=dialog]')
const text = () => dialog()!.textContent!.replace(/\s+/g, ' ')
const box = (label: string) => dialog()!.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)!
const has = (name: string) =>
  [...dialog()!.querySelectorAll('button')].some((button) => button.textContent!.trim() === name)
const press = (name: string) =>
  click([...dialog()!.querySelectorAll('button')].find((button) => button.textContent!.trim() === name)!)

test('replaces the config after showing the changes', async () => {
  const { app, calls } = await open()
  expect(calls('open_source')).toEqual([{ source: { kind: 'file', path: '/home/me/x.tar.gz' } }])
  expect(text()).toContain('9.8')
  expect(text()).toContain('environment.TOKEN')
  await press('Continue')
  expect(calls('preview_import')).toEqual([{ offer: 5, choice: { kind: 'replace', displays: false } }])
  expect(text()).toMatch(/Appearance.*Corner radius.*10.*3/)
  await press('Replace')
  expect(calls('apply_import')).toEqual([{ preview: 1 }])
  expect(dialog()).toBeNull()
  const notice = app.get('[data-notice]')
  expect(notice.text()).toContain('the imported config')
  expect(notice.find('button').text()).toBe('Undo')
  expect(app.get('header [data-undo]').attributes('disabled')).toBeUndefined()
})

test('the displays can be taken over too', async () => {
  const { calls } = await open()
  box('Also use its display and graphics card settings').click()
  await flushPromises()
  await press('Continue')
  expect(calls('preview_import')).toEqual([{ offer: 5, choice: { kind: 'replace', displays: true } }])
})

test('adds the chosen sections', async () => {
  const { calls } = await open()
  await click(box('Add settings to mine'))
  const labels = [...dialog()!.querySelectorAll('[role=group] label')].map((label) => label.textContent!.trim())
  expect(labels).toEqual(['Appearance', 'Displays', 'Window Rules', 'Advanced'])
  expect([box('Appearance').checked, box('Window Rules').checked]).toEqual([true, true])
  // These fit one computer only, or can do harm.
  expect([box('Displays').checked, box('Advanced').checked]).toEqual([false, false])
  box('Window Rules').click()
  box('Advanced').click()
  await flushPromises()
  await press('Continue')
  expect(calls('preview_import')).toEqual([{ offer: 5, choice: { kind: 'add', sections: ['appearance', 'environment'] } }])
  expect(has('Add')).toBe(true)
  await press('Back')
  expect(box('Add settings to mine').checked).toBe(true)
  box('Appearance').click()
  box('Advanced').click()
  await flushPromises()
  expect(outside('Continue').hasAttribute('disabled')).toBe(true)
})

test('without a config there is nothing to add to', async () => {
  await open({ offer: { ...FILE, can_add: false } })
  expect(box('Add settings to mine').disabled).toBe(true)
})

test('restores a backup with its displays', async () => {
  const { app, calls } = await open({ restore: true, offer: { id: 6, manifest: null, sections: [], can_add: false } })
  expect(calls('open_source')).toEqual([{ source: { kind: 'backup', id: 'b' } }])
  expect(calls('preview_import')).toEqual([{ offer: 6, choice: { kind: 'replace', displays: true } }])
  box('Also use its display and graphics card settings').click()
  await flushPromises()
  expect(calls('preview_import').at(-1)).toEqual({ offer: 6, choice: { kind: 'replace', displays: false } })
  await press('Restore')
  expect(calls('apply_import')).toEqual([{ preview: 2 }])
  expect(app.get('[data-notice]').text()).toContain('the restored backup')
})

test('an answer to an older question is ignored', async () => {
  let answer: (preview: Partial<Preview>) => void = () => {}
  const slow = new Promise<Partial<Preview>>((resolve) => (answer = resolve))
  const { calls } = await open({
    restore: true,
    offer: { id: 6, manifest: null, sections: [], can_add: false },
    previews: [slow, { values: [{ path: ['layout', 'gap'], before: 1, after: 77 }] }],
  })
  expect(outside('Restore', '[role=dialog] button').hasAttribute('disabled')).toBe(true)
  box('Also use its display and graphics card settings').click()
  await flushPromises()
  answer({ values: [{ path: ['layout', 'gap'], before: 1, after: 55 }] })
  await flushPromises()
  expect(text()).toContain('77')
  expect(text()).not.toContain('55')
  await press('Restore')
  expect(calls('apply_import')).toEqual([{ preview: 2 }])
})

test('errors turn the button off and say where they are', async () => {
  const error = { severity: 'error', message: 'expected a value', file: '/c/general.toml', line: 7, column: 1 }
  await open({ previews: [{ errors: [error] }] })
  await press('Continue')
  expect(text()).toContain('expected a value')
  expect(text()).toContain('/c/general.toml:7')
  expect(outside('Replace', '[role=dialog] button').hasAttribute('disabled')).toBe(true)
})

test('commands are always visible, and only text', async () => {
  const command = { kind: 'command' as const, path: ['keybinds', 'Mod+A'], entry: null, text: 'spawn <img src=x onerror=alert(1)>' }
  await open({ previews: [{ commands: Array.from({ length: 30 }, () => command) }] })
  await press('Continue')
  expect(text()).toContain('These commands can run on your computer')
  expect(text().split('spawn <img src=x onerror=alert(1)>')).toHaveLength(31)
  expect(text()).toContain('Mod+A')
  expect(dialog()!.querySelector('img')).toBeNull()
})

test('values of environment variables are hidden at first', async () => {
  await open({ previews: [{ values: [{ path: ['environment', 'TOKEN'], before: 'old-secret', after: 'new-secret' }] }] })
  await press('Continue')
  expect(dialog()!.innerHTML).not.toContain('secret')
  await click(dialog()!.querySelector('[aria-label="Show the value of TOKEN"]')!)
  expect(text()).toContain('new-secret')
})

test('new and changed environment variables are pointed out', async () => {
  const values = [
    { path: ['environment', 'LD_PRELOAD'], before: null, after: '/tmp/evil.so' },
    { path: ['environment', 'EDITOR'], before: 'vi', after: 'nano' },
    { path: ['environment', 'GONE'], before: 'x', after: null },
  ]
  await open({ previews: [{ values }] })
  await press('Continue')
  const box = dialog()!.querySelector('[data-variables]')!
  expect(box.textContent).toContain('can change how programs start')
  expect(box.textContent).toMatch(/LD_PRELOAD.*EDITOR/)
  expect(box.textContent).not.toContain('GONE')
  expect(box.textContent).not.toContain('evil')
  const show = box.querySelector<HTMLElement>('[aria-label="Show the value of LD_PRELOAD"]')!
  show.focus()
  await click(show)
  expect(document.activeElement!.textContent).toContain('/tmp/evil.so')
})

test('says when the comparison is ready', async () => {
  const lists = [{ list: ['window_rule'], added: [{}, {}], removed: [], reordered: true }]
  await open({ previews: [{ lists }] })
  const status = () => dialog()!.querySelector('[role=status]')!.textContent!.trim()
  await press('Continue')
  expect(status()).toBe('4 changes')
})

test('says when Umbriel would not accept it', async () => {
  await open({ previews: [{ errors: [{ severity: 'error', message: 'm', file: null, line: null, column: null }] }] })
  await press('Continue')
  expect(dialog()!.querySelector('[role=status]')!.textContent).toContain("Umbriel wouldn't accept this config")
})

test('says what replacing leaves alone', async () => {
  await open()
  expect(text()).toContain('except your displays and graphics card')
  box('Also use its display and graphics card settings').click()
  await flushPromises()
  expect(text()).not.toContain('except your displays')
})

test('warns about missing shortcuts and the countdown', async () => {
  await open({ previews: [{ no_keybinds: true, needs_trial: true }] })
  await press('Continue')
  expect(text()).toContain('You would have no keyboard shortcuts.')
  expect(text()).toContain('go back by itself')
})

test('a config that changed meanwhile is compared again', async () => {
  const changed: AppMessage = { code: 'import_changed', params: { file: MAIN } }
  const { calls } = await open({ apply: () => { throw changed } })
  await press('Continue')
  await press('Replace')
  expect(calls('preview_import')).toHaveLength(2)
  expect(calls('apply_import')).toHaveLength(1)
  expect(text()).toContain('Your config has changed')
  expect(outside('Replace', '[role=dialog] button').hasAttribute('disabled')).toBe(false)
})

test('says when there is nothing to change', async () => {
  await open({ previews: [{ files: [], values: [] }] })
  await press('Continue')
  expect(text()).toContain('Your config already matches this file')
  expect(has('Replace')).toBe(false)
})

test('says why a file can not be used', async () => {
  const { app } = await openApp(stateWith([]), {
    section: 'Files & Backups',
    answer: (command) => {
      if (command === 'choose_file') return '/x'
      if (command === 'open_source') throw { code: 'import_not_an_export', params: { file: '/x' } }
    },
  })
  await app.findAll('main button').find((button) => button.text() === 'Import...')!.trigger('click')
  await flushPromises()
  expect(dialog()).toBeNull()
  expect(app.find('[data-notice]').exists()).toBe(true)
})

test('says why there is no preview', async () => {
  await open({ previews: [{ code: 'last_display', params: {} }] })
  await press('Continue')
  expect(dialog()!.querySelector('[role=alert]')!.textContent).toContain("last display can't be turned off")
  expect(outside('Replace', '[role=dialog] button').hasAttribute('disabled')).toBe(true)
})

test('rules are shown as a sentence, and skipped settings with the reason', async () => {
  const rule = { match: { app_id: 'firefox' }, opacity: 0.5 }
  const skipped = { path: ['keybinds', 'Mod+N'], reason: { code: 'save_read_only' as const, params: { file: '/c/noctalia.toml' } } }
  await open({ previews: [{ values: [], lists: [{ list: ['window_rule'], added: [rule], removed: [], reordered: true }], skipped: [skipped] }] })
  await press('Continue')
  expect(text()).toMatch(/Added.*firefox.*Opacity 0.5/)
  expect(text()).toContain('in another order')
  await click(outside('Skipped', '[role=dialog] button'))
  expect(text()).toContain('Mod+N')
  expect(text()).toContain('/c/noctalia.toml')
})

test('large groups start closed', async () => {
  const values = Array.from({ length: 500 }, (_, index) => ({ path: ['keybinds', `Mod+F${index}`], before: null, after: 'spawn x' }))
  await open({ previews: [{ values: [...values, ...PREVIEW.values] }] })
  await press('Continue')
  expect(text()).not.toContain('Mod+F499')
  expect(text()).toContain('Corner radius')
  const group = outside('Keybinds', '[role=dialog] button')
  expect(group.textContent).toContain('500')
  await click(group)
  expect(text()).toContain('Mod+F499')
})

test('old errors are gone after an import', async () => {
  await open()
  const config = useConfigStore()
  const setting = config.sections.flatMap((section) => section.cards).flatMap((card) => card.settings)[0]!
  await press('Close')
  clearMocks()
  await config.save(setting, { kind: 'set', value: 1 })
  expect(config.errorOf(setting)).not.toBeNull()
  mockIPC((command) => (command === 'apply_import' ? { kind: 'saved', value: { state: config.state, applied: true } } : null))
  await config.applyImport(1, 'import')
  expect(config.errorOf(setting)).toBeNull()
})
