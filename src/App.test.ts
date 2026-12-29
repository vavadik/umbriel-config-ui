import type { AppMessage } from '@/bindings/AppMessage'
import type { ConfigState } from '@/bindings/ConfigState'
import { createAppI18n } from '@/i18n'
import { makeState, makeTree } from '@/test/state'
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { enableAutoUnmount, flushPromises, mount, type VueWrapper } from '@vue/test-utils'
import { createPinia } from 'pinia'
import App from './App.vue'

const folder = '/home/me/.config/umbriel'
const notRunning: AppMessage = { code: 'umbriel_not_running', params: {} }

enableAutoUnmount(afterEach)
afterEach(clearMocks)

/** Each reply answers one load; the last one repeats. */
async function open(...replies: (ConfigState | AppMessage)[]) {
  mockIPC((command) => {
    if (command !== 'load_config') return
    const reply = replies.length > 1 ? replies.shift()! : replies[0]!
    if ('code' in reply) throw reply
    return reply
  })
  const app = mount(App, { attachTo: document.body, global: { plugins: [createPinia(), createAppI18n('en')] } })
  await flushPromises()
  return app
}

const button = (app: VueWrapper, text: string) => app.findAll('button').find((button) => button.text() === text)!
const nav = (app: VueWrapper) => app.findAll('nav[aria-label="Sections"] button')
const heading = (app: VueWrapper) => app.find('h2').text()

const changedState = () =>
  makeState({
    tree: makeTree({
      origins: [{ path: ['appearance', 'border_width'], file: `${folder}/general.toml`, line: 3 }],
      entries: [{ list: 'window_rule', file: `${folder}/rules.toml`, line: 1, value: { name: 'Games', blur: true } }],
    }),
  })

test('lists all 18 sections and opens Appearance first', async () => {
  const app = await open(makeState())
  expect(nav(app)).toHaveLength(18)
  expect(heading(app)).toBe('Appearance')
  expect(app.find('[aria-current=page]').text()).toBe('Appearance')
})

test('choosing a section shows its cards', async () => {
  const app = await open(changedState())
  await button(app, 'Window Rules').trigger('click')
  expect(heading(app)).toBe('Window Rules')
  expect(app.find('main').text()).toContain('Games')
  expect(app.find('main').text()).toContain('rules.toml')
})

test('a section with nothing set says so', async () => {
  const app = await open(makeState())
  await button(app, 'Layer Rules').trigger('click')
  expect(app.find('main').text()).toContain('Nothing is set here')
})

test('searching shows results from several sections; clearing returns to the section', async () => {
  const app = await open(makeState())
  await app.find('input[type=search]').setValue('border')
  expect(app.findAll('main h3').map((title) => title.text())).toEqual(expect.arrayContaining(['Appearance', 'Colors']))
  await app.find('input[type=search]').setValue('zzz')
  expect(app.find('main').text()).toContain('No settings match')
  await app.find('input[type=search]').setValue('')
  expect(heading(app)).toBe('Appearance')
})

test('a search with many results shows the first ones and says how many there are', async () => {
  const app = await open(makeState())
  await app.find('input[type=search]').setValue('a')
  expect(app.find('main').text()).toMatch(/first 100 of \d{3} results/)
})

test('choosing a section leaves the search', async () => {
  const app = await open(makeState())
  await app.find('input[type=search]').setValue('border')
  await button(app, 'Layout').trigger('click')
  expect(heading(app)).toBe('Layout')
  expect(app.find<HTMLInputElement>('input[type=search]').element.value).toBe('')
})

test('"Only my changes" hides untouched settings and empty cards', async () => {
  const app = await open(changedState())
  expect(app.find('main').text()).toContain('Blur')
  await app.find('[role=switch][aria-label="Only my changes"]').trigger('click')
  expect(app.find('main').text()).toContain('Border width')
  expect(app.find('main').text()).not.toContain('Blur')
  await button(app, 'Layout').trigger('click')
  expect(app.find('main').text()).toContain('You have no changes here')
})

test('not running: explains and Retry loads again', async () => {
  const app = await open(notRunning, makeState())
  expect(app.text()).toContain("Umbriel isn't running")
  await button(app, 'Retry').trigger('click')
  await flushPromises()
  expect(heading(app)).toBe('Appearance')
})

test('an unexpected failure is shown, not hidden', async () => {
  const app = await open({ code: 'umbriel_failed', params: { command: 'config dump', detail: 'something odd' } })
  expect(app.text()).toContain('something odd')
  expect(button(app, 'Retry').exists()).toBe(true)
})

test('config errors are listed with file and line above the settings', async () => {
  const file = `${folder}/a.toml`
  const app = await open(
    makeState({
      diagnostics: [{ severity: 'error', message: 'unknown key', file, line: 4, column: 2 }],
      tree: null,
      tree_error: { code: 'config_unreadable', params: { file, detail: 'bad' } },
    }),
  )
  const message = app.findAll('li span').find((element) => element.text() === 'unknown key')!
  // Umbriel's error color can be unreadable on a light background, so only the icon uses it.
  expect(message.classes().join()).not.toMatch(/destructive|warning/)
  expect(app.find('li [aria-label="Error"]').exists()).toBe(true)
  expect(app.text()).toContain("Umbriel can't use the newest version of your files")
  expect(app.text()).toContain(`${file}:4`)
  expect(app.text()).toContain("can't show which file")
  expect(heading(app)).toBe('Appearance')
  expect(app.find('[role=switch][aria-label="Only my changes"]').attributes('disabled')).toBeDefined()
})

test('a warning does not claim that Umbriel ignores the files', async () => {
  const app = await open(
    makeState({ diagnostics: [{ severity: 'warning', message: 'odd', file: null, line: null, column: null }] }),
  )
  expect(app.find('li [aria-label="Warning"]').exists()).toBe(true)
  expect(app.text()).not.toContain('newest version')
})

test('explains that there is no personal config yet', async () => {
  const app = await open(makeState({ is_user_config: false, config_path: '/usr/share/umbriel/config.toml' }))
  expect(app.text()).toContain("don't have your own Umbriel config yet")
})

test('a mismatched list says so', async () => {
  const app = await open(makeState({ mismatched_lists: ['window_rule'] }))
  expect(app.text()).not.toContain('differ from what Umbriel is using')
  await button(app, 'Window Rules').trigger('click')
  expect(app.text()).toContain('differ from what Umbriel is using')
})

test('Files & Backups lists files in load order with owner and missing ones marked', async () => {
  const file = (name: string, owner: 'user' | 'app' | 'noctalia', exists: boolean) => ({
    path: `${folder}/${name}`,
    owner,
    optional: !exists,
    exists,
  })
  const files = [file('general.toml', 'user', true), file('noctalia.toml', 'noctalia', false), file('config.toml', 'user', true)]
  const app = await open(makeState({ tree: makeTree({ files }) }))
  await button(app, 'Files & Backups').trigger('click')
  const rows = app.findAll('main li').map((row) => row.text())
  expect(rows).toHaveLength(3)
  expect(rows[0]).toContain('general.toml')
  expect(rows[1]).toContain('Noctalia')
  expect(rows[1]).toContain('Missing')
  expect(rows[2]).not.toContain('Missing')
})

test('Reload keeps the active section and search', async () => {
  const app = await open(makeState(), changedState())
  await button(app, 'Window Rules').trigger('click')
  await button(app, 'Reload').trigger('click')
  await flushPromises()
  expect(heading(app)).toBe('Window Rules')
  expect(app.find('main').text()).toContain('Games')

  await app.find('input[type=search]').setValue('border')
  await button(app, 'Reload').trigger('click')
  await flushPromises()
  expect(app.find<HTMLInputElement>('input[type=search]').element.value).toBe('border')
})

test('Ctrl+F focuses the search', async () => {
  const app = await open(makeState())
  window.dispatchEvent(new KeyboardEvent('keydown', { key: 'f', ctrlKey: true }))
  expect(document.activeElement).toBe(app.find('input[type=search]').element)
})
