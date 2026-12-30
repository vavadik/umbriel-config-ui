import type { Display } from '@/bindings/Display'
import type { DisplayTrial } from '@/bindings/DisplayTrial'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import { createAppI18n } from '@/i18n'
import { useConfigStore } from '@/stores/config'
import { useDisplaysStore } from '@/stores/displays'
import { makeDisplay, threeDisplays } from '@/test/displays'
import { defaultValues, makeState, setValue } from '@/test/state'
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia } from 'pinia'
import { h } from 'vue'

afterEach(clearMocks)

const VISTA = 'Acme Vista 27 A1'
const OFFICE = 'Nova Office 24 B2'

async function open(output: Record<string, JsonValue> = {}, displays: Display[] = threeDisplays()) {
  const trials: DisplayTrial[] = []
  let connected = displays
  let state = makeState({ values: setValue(defaultValues(), ['output'], output) })
  mockIPC((command, payload) => {
    if (command === 'load_config') return state
    if (command === 'list_displays') return connected
    if (command === 'try_displays') {
      trials.push(structuredClone(payload as { trial: DisplayTrial }).trial)
      return { kind: 'trial', value: { id: 1, subject: { kind: 'displays' }, seconds: 15 } }
    }
    if (command === 'keep_trial') return { state, applied: true }
    if (command === 'revert_trial') return state
    return null
  })
  let store!: ReturnType<typeof useDisplaysStore>
  let config!: ReturnType<typeof useConfigStore>
  const setup = () => {
    config = useConfigStore()
    store = useDisplaysStore()
    return () => h('div')
  }
  mount({ setup }, { global: { plugins: [createPinia(), createAppI18n('en')] } })
  await config.load()
  await store.refresh()
  const connect = async (next: Display[]) => {
    connected = next
    await store.refresh()
  }
  const reload = async (output: Record<string, JsonValue>) => {
    state = makeState({ values: setValue(defaultValues(), ['output'], output) })
    await config.load()
  }
  const at = () => store.boxes.map(({ id, x, y }) => [id, x, y])
  const waits = () => store.waiting.map(({ display, keys }) => [display.name, ...keys])
  return { store, config, trials, connect, reload, at, waits }
}
const placed = { [VISTA]: { position: [0, 0], scale: 1.5 }, [OFFICE]: { position: [2560, 0], transform: '90' } }
const set = (path: string[], value: JsonValue) => ({ path: ['output', ...path], action: { kind: 'set', value } })
const reset = (path: string[]) => ({ path: ['output', ...path], action: { kind: 'reset' } })

test('displays that are on have a box, and the first one is selected', async () => {
  const { store, at } = await open()
  expect(at()).toEqual([['DP-1', 0, 0], ['HDMI-A-1', 2560, 0]])
  expect(store.boxes[1]).toMatchObject({ width: 1200, height: 1920 })
  expect(store.selected?.name).toBe('DP-1')
})

test('a change that is taken back does not wait', async () => {
  const { store, waits } = await open(placed)
  store.set('DP-1', 'scale', 2)
  expect(waits()).toEqual([['DP-1', 'scale'], ['HDMI-A-1', 'position']])
  store.set('DP-1', 'scale', 1.5)
  expect(waits()).toEqual([])
  store.place('DP-1', 5, 5)
  store.place('DP-1', 0, 0)
  expect(waits()).toEqual([])
})

test('a new size moves the neighbors', async () => {
  const { store, at } = await open(placed)
  store.set('DP-1', 'scale', 1)
  expect(at()).toEqual([['DP-1', 0, 0], ['HDMI-A-1', 3840, 0]])
  expect(store.problems).toEqual([])
})

test('displays without positions are left to Umbriel', async () => {
  const { store, at, trials } = await open()
  store.set('DP-1', 'scale', 1)
  expect(at()).toEqual([['DP-1', 0, 0], ['HDMI-A-1', 3840, 0]])
  await store.apply()
  expect(trials).toEqual([{ changes: [set([VISTA, 'scale'], 1)], places: [] }])
})

test('moving a display fixes the others in place', async () => {
  const { store, trials, waits } = await open()
  store.place('HDMI-A-1', -1200, 0)
  expect(waits()).toEqual([['HDMI-A-1', 'position']])
  await store.apply()
  const changes = [set([VISTA, 'position'], [0, 0]), set([OFFICE, 'position'], [-1200, 0])]
  expect(trials).toEqual([{ changes, places: [] }])
})

test('apply sends everything once, and what is kept no longer waits', async () => {
  const { store, config, trials, waits } = await open(placed)
  store.set('DP-1', 'transform', '180')
  store.set('HDMI-A-1', 'mode', 'highest_refresh')
  await store.apply()
  expect(trials).toHaveLength(1)
  expect(trials[0]!.changes).toEqual([set([VISTA, 'transform'], '180'), set([OFFICE, 'mode'], 'highest_refresh')])
  expect(waits()).toHaveLength(2)
  await config.keepTrial()
  expect(waits()).toEqual([])
})

test('going back keeps the changes waiting', async () => {
  const { store, config, waits } = await open(placed)
  store.set('DP-1', 'transform', '180')
  await store.apply()
  await config.revertTrial()
  await flushPromises()
  expect(waits()).toEqual([['DP-1', 'transform']])
  store.discard()
  expect(waits()).toEqual([])
})

test('placing automatically', async () => {
  const { store, at, trials } = await open({ [VISTA]: { position: [1200, 0] }, [OFFICE]: { position: [0, 0] } }, [
    { ...threeDisplays()[0]!, position: [1200, 0] },
    { ...threeDisplays()[1]!, position: [0, 0] },
  ])
  store.placeAutomatically()
  expect(at()).toEqual([['DP-1', 0, 0], ['HDMI-A-1', 2560, 0]])
  await store.apply()
  const changes = [reset([VISTA, 'position']), reset([OFFICE, 'position'])]
  expect(trials).toEqual([{ changes, places: [[VISTA, [0, 0]], [OFFICE, [2560, 0]]] }])
})

test('placing automatically takes back a move of displays that never had positions', async () => {
  const { store, waits } = await open()
  store.place('DP-1', 9, 9)
  store.placeAutomatically()
  expect(waits()).toEqual([])
})

test('dragging after placing automatically', async () => {
  const { store, at, trials } = await open(placed)
  store.placeAutomatically()
  store.place('HDMI-A-1', 0, 1440)
  expect(at()).toEqual([['DP-1', 0, 0], ['HDMI-A-1', 0, 1440]])
  await store.apply()
  expect(trials).toEqual([{ changes: [set([OFFICE, 'position'], [0, 1440])], places: [] }])
})

test('turning on a display attaches it', async () => {
  const { store, trials } = await open(placed)
  store.set('eDP-1', 'enabled', true)
  expect(store.boxes).toHaveLength(3)
  expect(store.problems).toEqual([])
  await store.apply()
  expect(trials[0]!.changes.map(({ path }) => path.slice(1).join('.'))).toEqual(['eDP-1.enabled', 'eDP-1.position'])
})

test('a display that goes off needs no position', async () => {
  const { store, waits } = await open(placed)
  store.place('HDMI-A-1', 2560, 100)
  store.set('HDMI-A-1', 'enabled', false)
  expect(waits()).toEqual([['HDMI-A-1', 'enabled']])
})

test('the last display stays on', async () => {
  const { store, config, waits } = await open()
  store.set('DP-1', 'enabled', false)
  store.set('HDMI-A-1', 'enabled', false)
  expect(waits()).toEqual([['DP-1', 'enabled']])
  expect(config.notice).toMatchObject({ kind: 'failed', failure: { code: 'last_display' } })
})

test('an unplugged display takes its changes along', async () => {
  const { store, connect, waits } = await open(placed)
  store.set('DP-1', 'transform', '180')
  store.set('HDMI-A-1', 'transform', 'normal')
  await connect(threeDisplays().slice(0, 1))
  expect(waits()).toEqual([['DP-1', 'transform']])
})

test('what the files say by now no longer waits', async () => {
  const { store, reload, waits } = await open(placed)
  store.set('DP-1', 'transform', '180')
  await reload({ ...placed, [VISTA]: { ...placed[VISTA], transform: '180' } })
  expect(waits()).toEqual([])
})

test('a reset waits as well', async () => {
  const { store, trials } = await open(placed)
  store.reset('HDMI-A-1', 'transform')
  expect(store.boxes[1]).toMatchObject({ width: 1920, height: 1200 })
  await store.apply()
  expect(trials[0]!.changes).toEqual([reset([OFFICE, 'transform'])])
})

test('a reset of something that is not set changes nothing', async () => {
  const { store, waits } = await open()
  store.reset('DP-1', 'mode')
  expect(waits()).toEqual([])
})

test('the port can be chosen for a display without settings', async () => {
  const { store, trials } = await open()
  store.choose('DP-1', 'port')
  store.set('DP-1', 'scale', 1)
  await store.apply()
  expect(trials[0]!.changes).toEqual([set(['DP-1', 'scale'], 1)])
})

test('a display that can not be placed next to itself', async () => {
  const { store } = await open({}, [makeDisplay()])
  store.place('DP-1', 50, 50)
  expect(store.problems).toEqual([])
})

test('a size that Umbriel rounds down leaves no gap', async () => {
  const { store, trials } = await open({ 'DP-1': { position: [0, 0] }, 'DP-2': { position: [1920, 0] } }, [
    makeDisplay(),
    makeDisplay({ name: 'DP-2', position: [1920, 0] }),
  ])
  store.set('DP-1', 'scale', 1.2)
  await store.apply()
  expect(trials[0]!.changes[1]).toEqual(set(['DP-2', 'position'], [1599, 0]))
})

describe('some positions are automatic', () => {
  const mixed = () => [makeDisplay({ position: [1920, 0] }), makeDisplay({ name: 'DP-2', position: [0, 0] })]

  test('placing automatically tries every place the displays will have', async () => {
    const { store, at, trials } = await open({ 'DP-2': { position: [0, 0] } }, mixed())
    store.placeAutomatically()
    expect(at()).toEqual([['DP-1', 0, 0], ['DP-2', 1920, 0]])
    await store.apply()
    const places = [['DP-1', [0, 0]], ['DP-2', [1920, 0]]]
    expect(trials).toEqual([{ changes: [reset(['DP-2', 'position'])], places }])
  })

  test('a reset after a drag goes where Umbriel will put it', async () => {
    const { store, at, trials } = await open(placed)
    store.place('HDMI-A-1', 0, 1440)
    store.reset('DP-1', 'position')
    expect(at()).toEqual([['DP-1', 1200, 1440], ['HDMI-A-1', 0, 1440]])
    await store.apply()
    expect(trials[0]!.places).toEqual([[VISTA, [1200, 1440]]])
  })

  test('a new refresh rate moves nothing', async () => {
    const { store, trials } = await open({ 'DP-2': { position: [0, 0] } }, mixed())
    store.set('DP-1', 'mode', '1920x1080@50')
    await store.apply()
    expect(trials).toEqual([{ changes: [set(['DP-1', 'mode'], '1920x1080@50')], places: [] }])
  })
})

describe('two monitors with the same name and one section', () => {
  const twin = (name: string, x: number) => makeDisplay({ name, config_name: 'Acme Twin', label: 'Acme Twin', position: [x, 0] })
  const twins = () => [twin('DP-1', 0), twin('DP-2', 1920), makeDisplay({ name: 'eDP-1', position: [3840, 0] })]

  test('get the same settings', async () => {
    const { store, trials, at } = await open({ 'Acme Twin': {} }, twins())
    store.set('DP-1', 'scale', 2)
    expect(store.boxes.map(({ width }) => width)).toEqual([960, 960, 1920])
    expect(at()).toEqual([['DP-1', 0, 0], ['DP-2', 960, 0], ['eDP-1', 1920, 0]])
    await store.apply()
    expect(trials).toEqual([{ changes: [set(['Acme Twin', 'scale'], 2)], places: [] }])
  })

  test("can't be placed, and others can", async () => {
    const { store, trials, waits } = await open({ 'Acme Twin': {} }, twins())
    expect(store.isShared(twins()[0]!)).toBe(true)
    store.place('DP-1', 0, 500)
    expect(waits()).toEqual([])
    store.place('eDP-1', -1920, 0)
    await store.apply()
    expect(trials[0]!.changes).toEqual([set(['eDP-1', 'position'], [-1920, 0])])
  })

  test('are not turned off together when nothing else is on', async () => {
    const { store, config, waits } = await open({ 'Acme Twin': {} }, twins().slice(0, 2))
    store.set('DP-1', 'enabled', false)
    expect(waits()).toEqual([])
    expect(config.notice).toMatchObject({ failure: { code: 'last_display' } })
  })

  test('each have their own section without a shared one', async () => {
    const { store } = await open({}, twins())
    expect(store.isShared(twins()[0]!)).toBe(false)
  })
})
