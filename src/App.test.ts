import type { AppMessage } from '@/bindings/AppMessage'
import type { ConfigState } from '@/bindings/ConfigState'
import type { SmoothScrolling } from '@/bindings/SmoothScrolling'
import { createAppI18n } from '@/i18n'
import { makeState, makeTree, schema } from '@/test/state'
import { emit } from '@tauri-apps/api/event'
import { clearMocks, mockIPC, mockWindows } from '@tauri-apps/api/mocks'
import { enableAutoUnmount, flushPromises, mount, type VueWrapper } from '@vue/test-utils'
import { createPinia } from 'pinia'
import App from './App.vue'

const folder = '/home/me/.config/umbriel'
const notRunning: AppMessage = { code: 'umbriel_not_running', params: {} }

// The last one runs first, and unmounting still needs the mocks.
afterEach(clearMocks)
enableAutoUnmount(afterEach)

/** Each reply answers one load; the last one repeats. */
async function open(...replies: (ConfigState | AppMessage)[]) {
  mockWindows('main')
  mockIPC((command) => {
    if (command === 'list_actions') return []
    if (command !== 'load_config') return
    const reply = replies.length > 1 ? replies.shift()! : replies[0]!
    if ('code' in reply) throw reply
    return reply
  }, { shouldMockEvents: true })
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
      origins: [{ path: ['appearance', 'border_width'], file: `${folder}/general.toml`, line: 3, also_in: [] }],
      entries: [{ list: ['window_rule'], index: 0, inline: false, file: `${folder}/rules.toml`, line: 1, value: { name: 'Games', blur: true } }],
    }),
  })

test('lists all 18 sections and opens Appearance first', async () => {
  const app = await open(makeState())
  // And the app's own settings, below them.
  expect(nav(app)).toHaveLength(18 + 1)
  expect(nav(app).at(-1)!.text()).toBe('App Settings')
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

test('the buttons above the cards open and close them', async () => {
  const app = await open(makeState())
  const top = app.findAll('[aria-label="Groups in this section"] button').find((button) => button.text() === 'Blur')!
  const card = app.findAll('main [data-slot=collapsible-trigger]').find((button) => button.text() === 'Blur')!
  const isOpen = () => [top, card].map((button) => button.attributes('aria-expanded'))
  const scroll = vi.spyOn(Element.prototype, 'scrollIntoView')
  expect(isOpen()).toEqual(['true', 'true'])
  await top.trigger('click')
  expect(isOpen()).toEqual(['false', 'false'])
  expect(scroll).not.toHaveBeenCalled()
  await top.trigger('click')
  await flushPromises()
  expect(isOpen()).toEqual(['true', 'true'])
  // It may be far down the page.
  expect(scroll.mock.contexts).toEqual([app.find('[id="card-appearance.blur"]').element])
  await card.trigger('click')
  expect(isOpen()).toEqual(['false', 'false'])
  scroll.mockRestore()
})

test('a section with nothing set says so', async () => {
  const app = await open(makeState())
  await button(app, 'Layer Rules').trigger('click')
  expect(app.find('main').text()).toContain('There are none yet')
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
  const app = await open(makeState({ mismatched_lists: [['window_rule']] }))
  expect(app.text()).not.toContain('using a different list than the one in your files')
  await button(app, 'Window Rules').trigger('click')
  expect(app.text()).toContain('using a different list than the one in your files')
})

test('Files & Backups lists files in load order with owner and missing ones marked', async () => {
  const file = (name: string, owner: 'user' | 'app' | 'noctalia', exists: boolean) => ({
    path: `${folder}/${name}`,
    owner,
    optional: !exists,
    exists,
    read_only: null,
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

test('an edit outside the app appears by itself', async () => {
  const app = await open(makeState(), changedState())
  expect(app.find('main').text()).not.toContain('general.toml')
  await emit('config-changed')
  await flushPromises()
  expect(app.find('main').text()).toContain('general.toml')
})

describe('App Settings', () => {
  const off: SmoothScrolling = { saved: false, active: false, fixed: false }

  /** Opens the page and records the commands that change something. */
  async function openAppSettings(scrolling: SmoothScrolling, failure?: AppMessage) {
    const calls: unknown[] = []
    mockWindows('main')
    mockIPC((command, payload) => {
      if (command === 'load_config') return makeState()
      if (command === 'leftover_trial') return null
      if (command === 'smooth_scrolling') return scrolling
      if (command === 'list_actions') return []
      if (command === 'plugin:app|version') return '0.1.0'
      calls.push([command, payload])
      if (failure) throw failure
      if (command === 'set_smooth_scrolling') return { ...scrolling, saved: (payload as { on: boolean }).on }
    }, { shouldMockEvents: true })
    const app = mount(App, { attachTo: document.body, global: { plugins: [createPinia(), createAppI18n('en')] } })
    await flushPromises()
    await button(app, 'App Settings').trigger('click')
    await flushPromises()
    const toggle = app.find('main [role=switch][aria-label="Smooth scrolling"]')
    return { app, calls, toggle }
  }

  test('smooth scrolling is off, and needs no restart until it changes', async () => {
    const { app, toggle } = await openAppSettings(off)
    expect(heading(app)).toBe('App Settings')
    expect(app.find('[aria-current=page]').text()).toBe('App Settings')
    expect(toggle.attributes('aria-checked')).toBe('false')
    expect(button(app, 'Restart now')).toBeUndefined()
  })

  test('shows the versions a problem report needs', async () => {
    const { app } = await openAppSettings(off)
    const text = app.find('main').text()
    expect(text).toContain('Umbriel Settings 0.1.0')
    expect(text).toContain(`Umbriel ${schema.revision}`)
  })

  test('turning it on saves the choice and offers a restart', async () => {
    const { app, calls, toggle } = await openAppSettings(off)
    await toggle.trigger('click')
    await flushPromises()
    expect(calls).toEqual([['set_smooth_scrolling', { on: true }]])
    expect(toggle.attributes('aria-checked')).toBe('true')
    await button(app, 'Restart now').trigger('click')
    expect(calls.at(-1)).toEqual(['restart', {}])
  })

  test('a failed save keeps the old choice and says why', async () => {
    const failure: AppMessage = { code: 'settings_not_saved', params: { file: '/x', detail: 'disk full' } }
    const { app, toggle } = await openAppSettings(off, failure)
    await toggle.trigger('click')
    await flushPromises()
    expect(app.find('main').text()).toContain('disk full')
    expect(toggle.attributes('aria-checked')).toBe('false')
  })

  test('an environment variable shows what is used and locks the switch', async () => {
    const { app, toggle } = await openAppSettings({ saved: false, active: true, fixed: true })
    expect(toggle.attributes('aria-checked')).toBe('true')
    expect(toggle.attributes('disabled')).toBeDefined()
    expect(app.find('main').text()).toContain('WEBKIT_DISABLE_DMABUF_RENDERER')
    expect(button(app, 'Restart now')).toBeUndefined()
  })
})
