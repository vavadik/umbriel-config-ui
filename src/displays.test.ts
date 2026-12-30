import type { Display } from '@/bindings/Display'
import type { DisplayTrial } from '@/bindings/DisplayTrial'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import { buttonIn, clearMocks, MAIN, makeFile, openApp } from '@/test/app'
import { threeDisplays } from '@/test/displays'
import { defaultValues, makeState, makeTree, setValue } from '@/test/state'
import { enableAutoUnmount, flushPromises, type VueWrapper } from '@vue/test-utils'

// The last one runs first, and unmounting still needs the mocks.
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
