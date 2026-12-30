import type { Display } from '@/bindings/Display'
import type { DisplayTrial } from '@/bindings/DisplayTrial'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import { buttonIn, clearMocks, MAIN, makeFile, openApp } from '@/test/app'
import { threeDisplays } from '@/test/displays'
import { defaultValues, makeState, makeTree, setValue } from '@/test/state'
import { enableAutoUnmount, flushPromises, type VueWrapper } from '@vue/test-utils'

// The last one runs first, and unmounting still needs the mocks.
afterEach(() => vi.useRealTimers())
afterEach(clearMocks)
enableAutoUnmount(afterEach)

const VISTA = 'Acme Vista 27 A1'
const OFFICE = 'Nova Office 24 B2'
type Output = Record<string, Record<string, JsonValue>>

/** Opens the page with these sections, each value set in the main file. */
async function open(output: Output = {}, displays: Display[] = threeDisplays(), more: (command: string, payload: unknown) => unknown = () => undefined) {
  const trials: DisplayTrial[] = []
  const tree = makeTree({
    files: [makeFile(MAIN)],
    origins: Object.entries(output).flatMap(([name, values]) =>
      Object.keys(values).map((key) => ({ path: ['output', name, key], file: MAIN, line: 1, also_in: [] })),
    ),
  })
  const state = makeState({ values: setValue(defaultValues(), ['output'], output), tree })
  const opened = await openApp(state, {
    section: 'Displays',
    answer: (command, payload) => {
      const own = more(command, payload)
      if (own !== undefined) return own
      if (command === 'list_displays') return displays
      if (command === 'try_displays') {
        trials.push(structuredClone(payload as { trial: DisplayTrial }).trial)
        return { kind: 'trial', value: { id: 1, subject: { kind: 'displays' }, seconds: 15 } }
      }
    },
  })
  return { ...opened, trials }
}
const placed: Output = { [VISTA]: { position: [0, 0], scale: 1.5 }, [OFFICE]: { position: [2560, 0], transform: '90' } }

const drawn = (app: VueWrapper) => app.findAll<HTMLElement>('[data-display]')
const screen = (app: VueWrapper, name: string) => app.get<HTMLElement>(`[data-display="${name}"]`)
const px = (element: HTMLElement, side: 'left' | 'top' | 'width' | 'height') => parseFloat(element.style[side])
const at = (app: VueWrapper, name: string) => screen(app, name).attributes('aria-label')
const bar = (app: VueWrapper) => app.find('[data-waiting]')

/** Moves the pointer by this much of the desktop. */
async function drag(app: VueWrapper, name: string, x: number, y: number, altKey = false) {
  const element = screen(app, name).element
  const scale = px(element, 'width') / Number(element.dataset.width)
  const send = (type: string, clientX: number, clientY: number) =>
    element.dispatchEvent(new MouseEvent(type, { clientX, clientY, altKey, bubbles: true, button: 0 }))
  send('pointerdown', 100, 100)
  send('pointermove', 100 + (x * scale) / 2, 100 + (y * scale) / 2)
  send('pointermove', 100 + x * scale, 100 + y * scale)
  await flushPromises()
  const during = px(element, 'width')
  send('pointerup', 100 + x * scale, 100 + y * scale)
  await flushPromises()
  return { before: scale * Number(element.dataset.width), during }
}

describe('the picture', () => {
  test('displays are drawn in proportion', async () => {
    const { app } = await open()
    expect(drawn(app)).toHaveLength(2)
    const [vista, office] = drawn(app).map(({ element }) => element)
    expect(px(vista!, 'width') / px(vista!, 'height')).toBeCloseTo(2560 / 1440)
    expect(px(office!, 'width') / px(vista!, 'width')).toBeCloseTo(1200 / 2560)
    expect(px(office!, 'height') / px(vista!, 'height')).toBeCloseTo(1920 / 1440)
    expect(px(office!, 'left')).toBeCloseTo(px(vista!, 'left') + px(vista!, 'width'))
    expect(at(app, 'DP-1')).toBe('Acme Vista 27, at 0, 0')
  })

  test('dragging snaps to the other displays', async () => {
    const { app } = await open(placed)
    const { before, during } = await drag(app, 'HDMI-A-1', -3755, 12)
    expect(during).toBeCloseTo(before)
    expect(at(app, 'HDMI-A-1')).toBe('Nova Office 24, at -1200, 0')
  })

  test('Alt turns snapping off', async () => {
    const { app } = await open(placed)
    await drag(app, 'HDMI-A-1', -3755, 12, true)
    expect(at(app, 'HDMI-A-1')).toBe('Nova Office 24, at -1195, 12')
  })

  test('a click only selects', async () => {
    const { app } = await open(placed)
    await drag(app, 'HDMI-A-1', 0, 0)
    expect(screen(app, 'HDMI-A-1').attributes('aria-pressed')).toBe('true')
    expect(bar(app).exists()).toBe(false)
  })

  test('Escape gives up dragging', async () => {
    const { app } = await open(placed)
    const { element } = screen(app, 'HDMI-A-1')
    element.dispatchEvent(new MouseEvent('pointerdown', { clientX: 0, clientY: 0 }))
    element.dispatchEvent(new MouseEvent('pointermove', { clientX: 90, clientY: 0 }))
    await screen(app, 'HDMI-A-1').trigger('keydown', { key: 'Escape' })
    element.dispatchEvent(new MouseEvent('pointerup', { clientX: 90, clientY: 0 }))
    await flushPromises()
    expect(bar(app).exists()).toBe(false)
  })

  test('arrow keys move by 10, or 100 with Shift', async () => {
    const { app } = await open(placed)
    screen(app, 'HDMI-A-1').element.focus()
    await screen(app, 'HDMI-A-1').trigger('keydown', { key: 'ArrowDown' })
    expect(at(app, 'HDMI-A-1')).toBe('Nova Office 24, at 2560, 10')
    await screen(app, 'HDMI-A-1').trigger('keydown', { key: 'ArrowRight', shiftKey: true })
    expect(at(app, 'HDMI-A-1')).toBe('Nova Office 24, at 2660, 10')
    expect(document.activeElement).toBe(screen(app, 'HDMI-A-1').element)
    expect(app.get('[data-announce]').text()).toBe('Nova Office 24, at 2660, 10')
  })

  test('a gap is explained and can be fixed', async () => {
    const { app } = await open({ ...placed, [OFFICE]: { position: [2600, 0] } }, [
      threeDisplays()[0]!,
      { ...threeDisplays()[1]!, position: [2600, 0] },
    ])
    expect(app.get('main').text()).toContain("The pointer can't reach Nova Office 24")
    await buttonIn(app, 'Fix').trigger('click')
    expect(app.get('main').text()).not.toContain("can't reach")
    expect(at(app, 'HDMI-A-1')).toBe('Nova Office 24, at 2560, 0')
  })

  test('an overlap is explained and can be fixed', async () => {
    const { app } = await open(placed, [threeDisplays()[0]!, { ...threeDisplays()[1]!, position: [2500, 0] }])
    expect(app.get('main').text()).toContain('Nova Office 24 and Acme Vista 27 overlap')
    await buttonIn(app, 'Fix').trigger('click')
    expect(app.get('main').text()).not.toContain('Vista 27 overlap')
  })

  test('displays that are off can be turned on', async () => {
    const { app } = await open(placed)
    expect(app.get('[data-off]').text()).toContain('eDP-1')
    await buttonIn(app, 'Turn on eDP-1').trigger('click')
    expect(drawn(app)).toHaveLength(3)
    expect(app.find('[data-off]').exists()).toBe(false)
    expect(bar(app).text()).toContain('eDP-1: on or off, position')
  })

  test('without permission to save, nothing moves', async () => {
    const { app, set } = await open(placed)
    set({ can_save: false })
    const { emit } = await import('@tauri-apps/api/event')
    await emit('config-changed')
    await flushPromises()
    await drag(app, 'HDMI-A-1', -3755, 12)
    expect(at(app, 'HDMI-A-1')).toBe('Nova Office 24, at 2560, 0')
  })
})

test('Identify shows the names, and waits until they are gone', async () => {
  let calls = 0
  const { app } = await open({}, threeDisplays(), (command) => {
    if (command !== 'identify_displays') return
    calls++
    return null
  })
  vi.useFakeTimers()
  await buttonIn(app, 'Identify').trigger('click')
  await vi.advanceTimersByTimeAsync(2900)
  expect(buttonIn(app, 'Identify').attributes('disabled')).toBeDefined()
  await vi.advanceTimersByTimeAsync(200)
  expect(buttonIn(app, 'Identify').attributes('disabled')).toBeUndefined()
  expect(calls).toBe(1)
})

describe('waiting changes', () => {
  test('are named, and Discard drops them', async () => {
    const { app } = await open(placed)
    expect(bar(app).exists()).toBe(false)
    await drag(app, 'HDMI-A-1', -3760, 0)
    expect(bar(app).text()).toContain('Nova Office 24: position')
    await buttonIn(app, 'Discard').trigger('click')
    expect(bar(app).exists()).toBe(false)
    expect(at(app, 'HDMI-A-1')).toBe('Nova Office 24, at 2560, 0')
  })

  test('Apply starts the countdown', async () => {
    const { app, trials } = await open(placed)
    await drag(app, 'HDMI-A-1', -3760, 0)
    await buttonIn(app, 'Apply').trigger('click')
    await flushPromises()
    const change = { path: ['output', OFFICE, 'position'], action: { kind: 'set', value: [-1200, 0] } }
    expect(trials).toEqual([{ changes: [change], places: [] }])
    expect(document.body.textContent).toContain('Keep these display settings?')
  })

  test('a refusal is shown beside them', async () => {
    const { app } = await open(placed, threeDisplays(), (command) => {
      if (command === 'try_displays') throw { code: 'last_display', params: {} }
    })
    await drag(app, 'HDMI-A-1', -3760, 0)
    await buttonIn(app, 'Apply').trigger('click')
    await flushPromises()
    expect(bar(app).find('[role=alert]').exists()).toBe(true)
    expect(bar(app).text()).toContain('position')
  })

  test('survive looking at another page', async () => {
    const { app } = await open(placed)
    await drag(app, 'HDMI-A-1', -3760, 0)
    await buttonIn(app, 'Input').trigger('click')
    await buttonIn(app, 'Displays').trigger('click')
    await flushPromises()
    expect(bar(app).exists()).toBe(true)
  })

  test('Place automatically', async () => {
    const { app } = await open(placed)
    await buttonIn(app, 'Place automatically').trigger('click')
    expect(bar(app).text()).toContain('Acme Vista 27: position')
  })
})

test("without Umbriel's answer the page shows the sections of the files", async () => {
  const { app } = await open({ 'DP-1': { scale: 2 } }, [])
  expect(drawn(app)).toHaveLength(0)
  expect(app.find('[id="card-output.DP-1"]').exists()).toBe(true)
})

const options = () => [...document.querySelectorAll('[role=option]')].map((option) => option.textContent!.trim())
async function openMenu(app: VueWrapper, label: string) {
  await app.get(`main button[aria-label="${label}"]`).trigger('keydown', { key: 'Enter' })
  await flushPromises()
}
async function choose(app: VueWrapper, label: string, option: string) {
  await openMenu(app, label)
  const item = [...document.querySelectorAll<HTMLElement>('[role=option]')].find((item) => item.textContent!.trim() === option)!
  item.focus()
  item.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
  await flushPromises()
  await new Promise((resolve) => setTimeout(resolve))
}
const shown = (app: VueWrapper, label: string) => app.get(`main button[aria-label="${label}"]`).text()
const type = async (app: VueWrapper, label: string, text: string) => {
  const input = app.get(`main input[aria-label="${label}"]`)
  await input.setValue(text)
  await input.trigger('keydown', { key: 'Enter' })
  await flushPromises()
}
const row = (app: VueWrapper, label: string) => {
  const isIt = (row: { find: VueWrapper['find'] }) => row.find('.font-semibold').text() === label
  return app.findAll('[data-setting]').find((row) => isIt(row as never))!
}
/** Applies what waits and gives back the changes. */
async function applied(app: VueWrapper, trials: DisplayTrial[]) {
  await buttonIn(app, 'Apply').trigger('click')
  await flushPromises()
  return trials.at(-1)!.changes.map(({ path, action }) => [path.slice(1).join('.'), action.kind === 'set' ? action.value : null])
}

describe('the Display group', () => {
  test('resolution and refresh rate are separate', async () => {
    const { app, trials } = await open()
    expect(shown(app, 'Resolution')).toBe('3840 × 2160')
    expect(shown(app, 'Refresh rate')).toBe('143.999 Hz')
    await openMenu(app, 'Refresh rate')
    expect(options()).toEqual(['143.999 Hz', '59.997 Hz'])
    await choose(app, 'Refresh rate', '59.997 Hz')
    expect(shown(app, 'Refresh rate')).toBe('59.997 Hz')
    await choose(app, 'Resolution', '2560 × 1440')
    expect(shown(app, 'Refresh rate')).toBe('143.999 Hz')
    expect(await applied(app, trials)).toEqual([[`${VISTA}.mode`, '2560x1440@143.999']])
  })

  test.each([
    ['Always the highest refresh rate', 'highest_refresh'],
    ['Always the highest resolution', 'highest_resolution'],
  ])('%s', async (option, value) => {
    const { app, trials } = await open()
    await choose(app, 'Resolution', option)
    expect(shown(app, 'Resolution')).toBe(option)
    expect(shown(app, 'Refresh rate')).toBe('Automatic')
    expect(app.get('main button[aria-label="Refresh rate"]').attributes('disabled')).toBeDefined()
    expect(await applied(app, trials)).toEqual([[`${VISTA}.mode`, value]])
  })

  test('a custom mode', async () => {
    const { app, trials } = await open()
    await choose(app, 'Resolution', 'Custom…')
    expect(document.activeElement).toBe(app.get('main input[aria-label="Resolution"]').element)
    await type(app, 'Resolution', 'big')
    expect(row(app, 'Resolution').get('[role=alert]').text()).toContain('2560x1440@100')
    await type(app, 'Resolution', '2560x1440@100')
    expect(shown(app, 'Resolution')).toBe('2560 × 1440')
    expect(shown(app, 'Refresh rate')).toBe('100 Hz')
    expect(await applied(app, trials)).toEqual([[`${VISTA}.mode`, '2560x1440@100']])
  })

  test("a mode the display doesn't list stays visible", async () => {
    const { app } = await open({ [VISTA]: { mode: '5120x2880@75' } })
    expect(shown(app, 'Resolution')).toBe('5120 × 2880')
    expect(shown(app, 'Refresh rate')).toBe('75 Hz')
  })

  test('scale', async () => {
    const { app, trials } = await open()
    await openMenu(app, 'Scale')
    expect(options()).toEqual(['100%', '125%', '150%', '175%', '200%', '250%', '300%', 'Custom…'])
    await choose(app, 'Scale', 'Custom…')
    await type(app, 'Scale', '500')
    expect(row(app, 'Scale').get('[role=alert]').text()).toContain('between 25 and 400')
    await type(app, 'Scale', '110%')
    expect(shown(app, 'Scale')).toBe('110%')
    expect(await applied(app, trials)).toEqual([[`${VISTA}.scale`, 1.1]])
  })

  test('rotation', async () => {
    const { app, trials } = await open()
    await choose(app, 'Rotation', '90°')
    expect(await applied(app, trials)).toEqual([[`${VISTA}.transform`, '90']])
  })

  test('position', async () => {
    const { app } = await open()
    expect(row(app, 'Position').text()).toContain('Automatic')
    await type(app, 'Position: X', '-2560')
    expect(at(app, 'DP-1')).toBe('Acme Vista 27, at -2560, 0')
    expect(row(app, 'Position').text()).toContain('Not applied yet')
    expect(row(app, 'Position').text()).not.toContain('Automatic')
  })

  test('Reset waits too', async () => {
    const { app, trials, saves } = await open(placed)
    await row(app, 'Scale').findAll('button').find((button) => button.text() === 'Reset')!.trigger('click')
    expect(shown(app, 'Scale')).toBe('100%')
    expect(row(app, 'Scale').text()).toContain('Not applied yet')
    expect(row(app, 'Scale').text()).not.toContain('Reset')
    expect((await applied(app, trials))[0]).toEqual([`${VISTA}.scale`, null])
    expect(saves).toEqual([])
  })

  test('a display that is off has no position', async () => {
    const { app } = await open()
    await app.get('[data-off] button').trigger('click')
    expect(row(app, 'Use this display').exists()).toBe(true)
    expect(row(app, 'Position')).toBeUndefined()
  })

  test('says what is active now', async () => {
    const { app } = await open({}, [{ ...threeDisplays()[0]!, hdr_active: true }])
    expect(app.get('[data-now]').text()).toBe('3840 × 2160 at 143.999 Hz, HDR on')
  })

  test('the wheel changes nothing', async () => {
    const { app, saves } = await open(placed)
    for (const element of app.get('main').element.querySelectorAll<HTMLElement>('*')) {
      element.focus?.()
      const wheel = new WheelEvent('wheel', { deltaY: 100, bubbles: true, cancelable: true })
      element.dispatchEvent(wheel)
      expect(wheel.defaultPrevented).toBe(false)
    }
    await flushPromises()
    expect(bar(app).exists()).toBe(false)
    expect(saves).toEqual([])
  })
})

describe('the other groups', () => {
  const title = (app: VueWrapper, name: string) => app.findAll('main button').find((button) => button.text() === name)
  const labels = (app: VueWrapper) => app.findAll('[data-setting]').map((row) => row.get('.font-semibold').text())

  test('groups follow the design', async () => {
    const { app } = await open()
    for (const name of ['Gaming', 'Workspaces and layout', 'Effects']) await title(app, name)!.trigger('click')
    expect(title(app, 'Other')).toBeUndefined()
    const all = labels(app)
    expect(all.slice(0, 7)).toEqual(['Use this display', 'Resolution', 'Refresh rate', 'Scale', 'Rotation', 'Position', 'Start here'])
    expect(all.indexOf('HDR')).toBeLessThan(all.indexOf('Variable refresh rate'))
    expect(all).toContain('Screen effect')
  })

  test('the first change of a display makes its section', async () => {
    const { app, saves } = await open()
    expect(app.get('main button[aria-label="Start here"]').attributes('aria-checked')).toBe('false')
    await app.get('main button[aria-label="Start here"]').trigger('click')
    await flushPromises()
    const change = { path: ['output', VISTA, 'focus_at_startup'], action: { kind: 'set', value: true } }
    expect(saves).toEqual([{ kind: 'values', value: [change] }])
    expect(app.find('[data-owner]').exists()).toBe(false)
  })

  test('HDR starts the countdown at once, and other changes keep waiting', async () => {
    const started: unknown[] = []
    const { app } = await open(placed, threeDisplays(), (command, payload) => {
      if (command !== 'start_trial') return
      started.push(payload)
      return { kind: 'trial', value: { id: 2, subject: { kind: 'setting', path: ['output', VISTA, 'hdr'] }, seconds: 15 } }
    })
    await drag(app, 'HDMI-A-1', -3760, 0)
    await screen(app, 'DP-1').trigger('click')
    await choose(app, 'HDR', 'on')
    expect(started).toEqual([{ change: { path: ['output', VISTA, 'hdr'], action: { kind: 'set', value: 'on' } } }])
    expect(bar(app).text()).toContain('Nova Office 24: position')
  })

  const isOff = (app: VueWrapper, label: string) => app.get(`main button[aria-label="${label}"]`).attributes('disabled') !== undefined

  test('a limit is explained', async () => {
    const { app } = await open()
    expect(row(app, 'Brightness of normal content').text()).toContain('Changes nothing while HDR is off')
    expect(isOff(app, 'Curve of normal content')).toBe(false)
    await screen(app, 'HDMI-A-1').trigger('click')
    expect(row(app, 'HDR').text()).toContain("This display doesn't support HDR")
    expect(isOff(app, 'HDR')).toBe(true)
  })

  test('what the files set can be changed back', async () => {
    const { app } = await open({ [OFFICE]: { hdr: 'on' } })
    await screen(app, 'HDMI-A-1').trigger('click')
    expect(isOff(app, 'HDR')).toBe(false)
  })

  test('says whose settings these are', async () => {
    const { app } = await open({ [VISTA]: { scale: 1.5 }, 'HDMI-A-1': { transform: '90' } })
    expect(app.get('main').text()).toContain('follow this monitor to any port')
    await screen(app, 'HDMI-A-1').trigger('click')
    expect(app.get('main').text()).toContain('belong to the port HDMI-A-1')
  })

  test('an ignored section is named and shown', async () => {
    const { app } = await open({ [VISTA]: { scale: 1.5 }, 'DP-1': { scale: 2 } })
    expect(app.get('main').text()).toContain('Your settings for DP-1 are ignored')
    expect(app.find('[id="card-output.DP-1"]').exists()).toBe(true)
  })

  test('a new display asks what its settings belong to', async () => {
    const { app, saves } = await open()
    expect(buttonIn(app, 'Follow the monitor').attributes('aria-pressed')).toBe('true')
    await buttonIn(app, 'Stay with the port').trigger('click')
    await app.get('main button[aria-label="Start here"]').trigger('click')
    await flushPromises()
    expect(saves[0]).toMatchObject({ value: [{ path: ['output', 'DP-1', 'focus_at_startup'] }] })
    expect(app.find('[data-owner]').exists()).toBe(false)
    expect(app.get('main').text()).toContain('belong to the port DP-1')
  })

  test("displays that aren't connected are at the end", async () => {
    const { app } = await open({ ...placed, 'Old TV': { scale: 2 } })
    expect(app.get('main').text()).toContain('Settings of other displays')
    expect(app.findAll('[id^="card-output."]').map((card) => card.attributes('id'))).toEqual(['card-output.Old TV'])
    expect(buttonIn(app, 'Add display').exists()).toBe(true)
  })

  test('only my changes', async () => {
    const { app } = await open(placed)
    await app.get('header [role=switch], header button[aria-pressed]').trigger('click')
    await flushPromises()
    expect(drawn(app)).toHaveLength(2)
    expect(labels(app)).toEqual(['Scale', 'Position'])
  })
})

test('bit depth is 8 or 10', async () => {
  const started: unknown[] = []
  const { app } = await open({}, threeDisplays(), (command, payload) => {
    if (command !== 'start_trial') return
    started.push(payload)
    return { kind: 'trial', value: { id: 2, subject: { kind: 'setting', path: ['output', VISTA, 'bit_depth'] }, seconds: 15 } }
  })
  await openMenu(app, 'Bit depth')
  expect(options()).toEqual(['8 bit', '10 bit'])
  await choose(app, 'Bit depth', '10 bit')
  expect(started).toEqual([{ change: { path: ['output', VISTA, 'bit_depth'], action: { kind: 'set', value: 10 } } }])
})

test('monitors that share a section say so and stay in place', async () => {
  const twins = ['DP-1', 'DP-2'].map((name, index) => ({
    ...threeDisplays()[0]!, name, scale: 1, position: [index * 3840, 0] as [number, number],
  }))
  const { app } = await open({ [VISTA]: { vrr: 'always' } }, twins)
  expect(app.get('main').text()).toContain('DP-1 and DP-2 report the same name')
  await drag(app, 'DP-2', 0, 2160)
  expect(bar(app).exists()).toBe(false)
  expect(app.get('main input[aria-label="Position: X"]').attributes('disabled')).toBeDefined()
})
