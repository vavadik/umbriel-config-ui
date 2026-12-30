import type { BackupInfo } from '@/bindings/BackupInfo'
import type { ConfigState } from '@/bindings/ConfigState'
import type { ExportOffer } from '@/bindings/ExportOffer'
import type { Mention } from '@/bindings/Mention'
import { clearMocks, click, MAIN, openApp, outside, stateWith, type Options } from '@/test/app'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'

afterEach(clearMocks)
enableAutoUnmount(afterEach)

const mention = (kind: Mention['kind'], path: string[], text: string): Mention => ({ kind, path, entry: null, text })

const OFFER: ExportOffer = {
  files: [
    { path: MAIN, name: 'config.toml', kind: 'config', included: true },
    { path: '/other/x.toml', name: 'x.toml', kind: 'outside', included: false },
    { path: '/c/a.frag', name: 'a.frag', kind: 'named', included: true },
    { path: '/other/b.icc', name: 'b.icc', kind: 'unusable', included: false },
  ],
  mentions: [
    mention('command', ['keybinds', 'Mod+A'], 'spawn a'),
    mention('environment', ['environment', 'TOKEN'], 'hunter2'),
    mention('environment', ['environment', 'LANG'], 'de'),
  ],
}

const BACKUPS: BackupInfo[] = [
  { id: 'b', created: '2026-12-29T18-00-00Z', is_first: false, files: [MAIN, '/c/a.toml'] },
  { id: 'a', created: '2026-12-01T06-30-00Z', is_first: true, files: [MAIN] },
]

async function open(state: Partial<ConfigState> = {}, options: Options & { offer?: ExportOffer; target?: string | null } = {}) {
  const asked: [string, unknown][] = []
  const { offer = OFFER, target = '/home/me/x.tar.gz', answer, ...rest } = options
  const { app, set } = await openApp(stateWith([], state), {
    section: 'Files & Backups',
    ...rest,
    answer: (command, payload) => {
      if (command.startsWith('plugin') || /load|current|leftover|smooth/.test(command)) return
      asked.push([command, payload])
      const own = answer?.(command, payload)
      if (own !== undefined) return own
      if (command === 'list_backups') return BACKUPS
      if (command === 'export_offer') return offer
      if (command === 'choose_export_target') return target
      if (command === 'export_config') return []
    },
  })
  const last = (command: string) => asked.filter(([name]) => name === command).at(-1)?.[1]
  return { app, last, asked, set }
}

const dialog = () => document.querySelector<HTMLElement>('[role=dialog]')
const box = (label: string) => dialog()!.querySelector<HTMLInputElement>(`input[type=checkbox][aria-label="${label}"]`)!
const button = (app: Awaited<ReturnType<typeof open>>['app'], text: string) =>
  app.findAll('main button').find((button) => button.text() === text)!

test('shows the files and the backups', async () => {
  const { app, last } = await open()
  const text = app.get('main').text()
  expect(text).toContain(MAIN)
  const rows = app.findAll('[data-backup]').map((row) => row.text())
  const time = (iso: string) => new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' }).format(new Date(iso))
  expect(rows[0]).toContain(time('2026-12-29T18:00:00Z'))
  expect(rows[0]).toContain('2 files')
  expect(rows[0]).not.toContain('First')
  expect(rows[1]).toContain('First')
  await app.get(`[aria-label="Open ${MAIN}"]`).trigger('click')
  expect(last('open_file')).toEqual({ path: MAIN })
})

test('says when a file could not be opened', async () => {
  const { app } = await open({}, {
    answer: (command) => {
      if (command === 'open_file') throw { code: 'open_failed', params: { file: MAIN, detail: 'no app' } }
    },
  })
  await app.get(`[aria-label="Open ${MAIN}"]`).trigger('click')
  await flushPromises()
  expect(app.get('[data-notice]').text()).toContain('no app')
})

test('backups and import are there when the config is broken', async () => {
  const { app } = await open({ tree: null, can_save: false })
  expect(app.findAll('[data-backup]')).toHaveLength(2)
  expect(button(app, 'Export...').attributes('disabled')).toBeDefined()
  expect(button(app, 'Import...').attributes('disabled')).toBeUndefined()
  expect(app.get('[data-backup] button').attributes('disabled')).toBeUndefined()
})

test('a config that is not mine is not exported', async () => {
  const { app } = await open({ is_user_config: false, can_save: false })
  expect(button(app, 'Export...').attributes('disabled')).toBeDefined()
})

test('exports what is ticked', async () => {
  const { app, last } = await open()
  const start = button(app, 'Export...')
  ;(start.element as HTMLElement).focus()
  await start.trigger('click')
  await flushPromises()
  expect(box('config.toml')).toBeNull()
  expect(dialog()!.textContent).toContain('/other/b.icc')
  box('/other/x.toml').click()
  box('TOKEN').click()
  await click(outside('Save as'))
  expect(last('export_config')).toEqual({ choice: { outside: ['/other/x.toml'], leave_out: [1] }, target: '/home/me/x.tar.gz' })
  const { name } = last('choose_export_target') as { name: string }
  expect(name).toMatch(/^umbriel-config-\d{4}-\d\d-\d\d\.tar\.gz$/)
  expect(dialog()).toBeNull()
  expect(app.get('[data-notice]').text()).toContain('/home/me/x.tar.gz')
  await vi.waitFor(() => expect(document.activeElement).toBe(start.element))
})

test('values of environment variables are hidden at first', async () => {
  const { app } = await open()
  await button(app, 'Export...').trigger('click')
  await flushPromises()
  expect(dialog()!.innerHTML).not.toContain('hunter2')
  expect(dialog()!.textContent).toContain('spawn a')
  await click(dialog()!.querySelector('[aria-label="Show the value of TOKEN"]')!)
  expect(dialog()!.textContent).toContain('hunter2')
  expect(dialog()!.innerHTML).not.toContain('>de<')
})

test('a whole group can be left out', async () => {
  const { app, last } = await open()
  await button(app, 'Export...').trigger('click')
  await flushPromises()
  await click(dialog()!.querySelector('[data-group=environment] [data-none]')!)
  expect([box('TOKEN').checked, box('LANG').checked, box('Mod+A').checked]).toEqual([false, false, true])
  await click(outside('Save as'))
  expect((last('export_config') as { choice: unknown }).choice).toEqual({ outside: [], leave_out: [1, 2] })
})

test('a cancelled save keeps the choices', async () => {
  const { app, last } = await open({}, { target: null })
  await button(app, 'Export...').trigger('click')
  await flushPromises()
  box('TOKEN').click()
  await click(outside('Save as'))
  expect(last('export_config')).toBeUndefined()
  expect(box('TOKEN').checked).toBe(false)
})

test('says where a value that was left out still is', async () => {
  const { app } = await open({}, {
    answer: (command) => (command === 'export_config' ? [{ file: 'general.toml', line: 12 }] : undefined),
  })
  await button(app, 'Export...').trigger('click')
  await flushPromises()
  box('TOKEN').click()
  await click(outside('Save as'))
  const text = dialog()!.querySelector('[role=alert]')!.textContent!
  expect(text).toContain('general.toml, line 12')
  expect(text).toContain('/home/me/x.tar.gz')
  expect(box('TOKEN').checked).toBe(false)
})

test('says which values are too short to be searched for', async () => {
  const { app } = await open()
  await button(app, 'Export...').trigger('click')
  await flushPromises()
  box('TOKEN').click()
  await flushPromises()
  expect(dialog()!.textContent).not.toContain('too short')
  box('LANG').click()
  await flushPromises()
  expect(dialog()!.textContent).toContain("too short to look for in comments: LANG")
})

test('groups without anything in them are not shown', async () => {
  const { app } = await open({}, { offer: { files: OFFER.files.slice(0, 1), mentions: [] } })
  await button(app, 'Export...').trigger('click')
  await flushPromises()
  expect(dialog()!.querySelector('[data-group]')).toBeNull()
})

test('says why an export failed', async () => {
  const { app } = await open({}, {
    answer: (command) => {
      if (command === 'export_config') throw { code: 'export_failed', params: { file: '/x', detail: 'disk full' } }
    },
  })
  await button(app, 'Export...').trigger('click')
  await flushPromises()
  await click(outside('Save as'))
  expect(dialog()!.querySelector('[role=alert]')!.textContent).toContain('disk full')
})
