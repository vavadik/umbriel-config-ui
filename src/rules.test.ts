import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import { buttonIn, clearMocks, click, fill, makeEntries, MAIN, openApp, outside, stateWith, type Options } from '@/test/app'
import { makeWindow } from '@/test/windows'
import { enableAutoUnmount, flushPromises, type VueWrapper } from '@vue/test-utils'

afterEach(clearMocks)
enableAutoUnmount(afterEach)

const LIST = ['window_rule']
const windows = [
  makeWindow({ app_id: 'browser', title: 'News' }),
  makeWindow({ app_id: 'browser', title: 'Mail' }),
  makeWindow({ app_id: '', title: 'Odd (one)' }),
]

async function open(rules: JsonValue[], options: Options = {}) {
  const opened = await openApp(stateWith(makeEntries(LIST, rules.map((rule) => [MAIN, rule]))), {
    section: 'Window Rules',
    answer: (command) => (command === 'list_windows' ? windows : undefined),
    ...options,
  })
  const cards = () => opened.app.findAll('[data-entry-card]')
  if (rules.length) await cards()[0]!.get('[data-slot=collapsible-trigger]').trigger('click')
  await flushPromises()
  return { ...opened, cards }
}

const row = (app: VueWrapper, label: string) => {
  const rows = app.findAll('[data-setting]').filter((row) => row.text().startsWith(label))
  if (!rows[0]) throw new Error(`no row ${label}`)
  return rows[0]
}
const dialog = () => document.querySelector('[role=alertdialog]')

test('a rule reads as one line', async () => {
  const { cards } = await open([
    { match: { app_id: '^browser$' }, default_workspace: 2, default_floating: true },
    { match: { app_id: ['a', 'b'], is_floating: false }, opacity: 0.5, blur: true, border_width: 1, corner_radius: 2, vrr: 'on' },
    { opacity: 0.9 },
  ])
  const line = (index: number) => cards()[index]!.get('[data-slot=collapsible-trigger]').text().replace(/\s+/g, ' ')
  expect(line(0)).toBe('App ID ^browser$ → Floating, Workspace 2')
  expect(line(1)).toBe('App ID a or b, Floating: off → Blur, Border width 1, Corner radius 2, 2 more')
  expect(line(2)).toBe('Every window → Opacity 0.9')
})

test('an open rule has its conditions and its effects', async () => {
  const { app } = await open([{ match: { app_id: '^browser$' }, opacity: 0.9 }])
  const text = app.get('[data-entry-card]').text()
  expect(text).toContain('When a window matches')
  expect(text).toContain('Do this')
  expect(text).toContain('Matches 2 open windows')
  expect(row(app, 'App ID').exists()).toBe(true)
})

test('says "at most" when a condition can\'t be checked', async () => {
  const { app } = await open([{ match: { app_id: '^browser$', is_alone: true }, opacity: 0.9 }])
  expect(app.get('[data-entry-card]').text()).toContain('Matches at most 2 open windows')
})

test('a layer rule has no count', async () => {
  const entries = makeEntries(['layer_rule'], [[MAIN, { match: { namespace: 'bar' }, blur: true }]])
  const { app } = await openApp(stateWith(entries), { section: 'Layer Rules' })
  await app.get('[data-entry-card] [data-slot=collapsible-trigger]').trigger('click')
  await flushPromises()
  expect(app.get('[data-entry-card]').text()).toContain('When a layer matches')
  expect(app.get('[data-entry-card]').text()).not.toContain('open window')
})

test('a bad pattern is not sent', async () => {
  const { app, saves } = await open([{ match: { app_id: 'a' }, opacity: 0.9 }])
  await fill(app, 'App ID: entry 1', '[')
  expect(row(app, 'App ID').get('[role=alert]').text()).toBe('Not a valid pattern.')
  expect(saves).toEqual([])
})

test('a rule starts from an open window', async () => {
  const { app, saves } = await open([])
  await buttonIn(app, 'From an open window').trigger('click')
  await flushPromises()
  await click(outside('browser', '[role=option]'))
  expect(app.get<HTMLInputElement>('[data-draft] input[aria-label="App ID: entry 1"]').element.value).toBe('^browser$')
  await buttonIn(app.get('[data-draft]'), 'Cancel').trigger('click')
  await buttonIn(app, 'From an open window').trigger('click')
  await flushPromises()
  await click(outside('Odd (one)', '[role=option]'))
  expect(app.get<HTMLInputElement>('[data-draft] input[aria-label="Title: entry 1"]').element.value).toBe('^Odd \\(one\\)$')
  expect(saves).toEqual([])
})

describe('removing the last condition asks first', () => {
  const only = [{ match: { app_id: '^a$' }, opacity: 0.9 }]

  async function decide(app: VueWrapper, saves: unknown[]) {
    await flushPromises()
    expect(dialog()?.textContent).toContain('This rule will apply to every window')
    expect(document.activeElement?.textContent?.trim()).toBe('Cancel')
    expect(saves).toEqual([])
    await click(outside('Cancel'))
    expect(saves).toEqual([])
    expect(app.get<HTMLInputElement>('main input').element.value).toBe('^a$')
  }

  test('by removing the setting', async () => {
    const { app, saves } = await open(only)
    const remove = () => buttonIn(row(app, 'App ID'), 'Remove').trigger('click')
    await remove()
    await decide(app, saves)
    await remove()
    await flushPromises()
    await click(outside('Apply to every window'))
    expect(saves).toHaveLength(1)
  })

  test('by deleting its only pattern', async () => {
    const { app, saves } = await open(only)
    await buttonIn(row(app, 'App ID'), 'Remove entry 1').trigger('click')
    await decide(app, saves)
  })

  test('by emptying the field', async () => {
    const { app, saves } = await open(only)
    await fill(app, 'App ID: entry 1', '')
    await decide(app, saves)
  })

  test('from the search results', async () => {
    const { app, saves } = await open(only)
    await app.get('input[type=search]').setValue('match.app_id')
    await flushPromises()
    await buttonIn(row(app, 'App ID'), 'Remove entry 1').trigger('click')
    await decide(app, saves)
  })

  test('also when the others are only just being removed', async () => {
    const { app, saves } = await open([{ match: { app_id: '^a$', title: '^b$' }, opacity: 0.9 }], {
      onSave: () => new Promise<void>(() => {}),
    })
    await buttonIn(row(app, 'Title'), 'Remove').trigger('click')
    await flushPromises()
    expect(saves).toHaveLength(1)
    await buttonIn(row(app, 'App ID'), 'Remove').trigger('click')
    await flushPromises()
    expect(dialog()).not.toBeNull()
  })

  const both = [{ match: { app_id: '^a$', title: '^b$' }, opacity: 0.9 }]
  const removeSetting = async (app: VueWrapper, label: string) => {
    await buttonIn(row(app, label), 'Remove').trigger('click')
    await flushPromises()
  }

  /** Saves wait until they are let through or refused. */
  async function openSlow(rules: JsonValue[]) {
    const waiting: ((refusal?: unknown) => Promise<void>)[] = []
    const onSave = () =>
      new Promise<void>((resolve, reject) => {
        waiting.push(async (refusal) => {
          if (refusal) reject(refusal)
          else resolve()
          await flushPromises()
        })
      })
    return { ...(await open(rules, { onSave })), next: (refusal?: unknown) => waiting.shift()!(refusal) }
  }

  test('also after another edit was refused', async () => {
    const { app, saves, next } = await openSlow(both)
    await fill(app, 'Opacity', '0.5')
    await removeSetting(app, 'Title')
    await next({ code: 'save_rejected', params: { file: '', line: '', detail: '' } })
    expect(saves).toHaveLength(2)
    await removeSetting(app, 'App ID')
    expect(dialog()).not.toBeNull()
  })

  test('and the answer counts when an earlier edit is saved meanwhile', async () => {
    const { app, saves, next } = await openSlow(only)
    await fill(app, 'Opacity', '0.5')
    await removeSetting(app, 'App ID')
    await next()
    await click(outside('Apply to every window'))
    expect(saves[1]).toMatchObject({ value: { kind: 'edit', entry: { was: { match: { app_id: '^a$' }, opacity: 0.5 } } } })
    await next()
    expect(app.text()).not.toContain('The list has changed')
  })

  test('when a draft has none', async () => {
    const { app, saves } = await open([])
    await buttonIn(app, 'Add window rule').trigger('click')
    await buttonIn(app.get('[data-draft]'), 'Add a setting').trigger('click')
    await flushPromises()
    await click(outside('Opacity', '[role=option]'))
    await fill(app, 'Opacity', '0.5')
    const add = () => buttonIn(app.get('[data-draft-actions]'), 'Add').trigger('click')
    await add()
    await flushPromises()
    await click(outside('Cancel', '[role=alertdialog] button'))
    expect(saves).toEqual([])
    expect(app.find('[data-draft]').exists()).toBe(true)
    await add()
    await flushPromises()
    await click(outside('Apply to every window'))
    expect(saves).toHaveLength(1)
  })

  test('but not for a rule that never had any', async () => {
    const { app, saves } = await open([{ opacity: 0.9 }])
    await fill(app, 'Opacity', '0.5')
    expect(dialog()).toBeNull()
    expect(saves).toHaveLength(1)
  })
})
