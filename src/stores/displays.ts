import type { Action } from '@/bindings/Action'
import type { Change } from '@/bindings/Change'
import type { Display } from '@/bindings/Display'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import { attach, automaticPositions, logicalSize, problems as problemsOf, resized, type Box } from '@/lib/arrange'
import { notConnected, resolveMode, sectionOf, type UsedSection } from '@/lib/displays'
import type { Failure } from '@/lib/ipc'
import { isSame } from '@/lib/json'
import { defineStore } from 'pinia'
import { computed, ref, shallowReactive, watch } from 'vue'
import { useConfigStore } from './config'

/** What is applied together, because one alone could leave gaps. In the order of the page. */
export const COLLECTED = ['enabled', 'mode', 'scale', 'transform', 'position'] as const
export type CollectedKey = (typeof COLLECTED)[number]
type Waiting = Partial<Record<CollectedKey, Action>>

/** The connected displays, and changes that wait for Apply. */
export const useDisplaysStore = defineStore('displays', () => {
  const config = useConfigStore()
  const displays = computed(() => config.displays)
  const selectedName = ref<string | null>(null)
  const selected = computed(
    () => find(selectedName.value) ?? displays.value.find((display) => display.enabled) ?? displays.value[0] ?? null,
  )
  const changes = shallowReactive(new Map<string, Waiting>())
  const choices = shallowReactive(new Map<string, 'monitor' | 'port'>())

  const find = (name: string | null) => displays.value.find((display) => display.name === name)
  const sections = computed(() => Object.keys(Object(Object(config.state?.values).output)))

  function sectionFor(display: Display): UsedSection {
    return sectionOf(display, displays.value, sections.value, choices.get(display.name))
  }

  /** The displays that use the same section. Only monitors that report the same name can. */
  function sharing(display: Display): Display[] {
    const { name, exists } = sectionFor(display)
    return exists ? displays.value.filter((other) => sectionFor(other).name === name) : [display]
  }

  /** One position can't be right for several displays. */
  const isShared = (display: Display) => sharing(display).length > 1

  /** Sections without a connected display, and those that Umbriel doesn't look at. */
  const others = computed(() => [
    ...notConnected(sections.value, displays.value),
    ...displays.value.flatMap((display) => sectionFor(display).ignored ?? []),
  ])

  /** What the config says, or null. */
  function saved(display: Display, key: string): JsonValue {
    const section = Object(Object(Object(config.state?.values).output)[sectionFor(display).name])
    return section[key] ?? null
  }

  const waitingFor = (display: Display, key: CollectedKey) => changes.get(display.name)?.[key]

  /** What the config would say after Apply. Null when nothing is set. */
  function chosen(display: Display, key: CollectedKey): JsonValue {
    const action = waitingFor(display, key)
    if (action) return action.kind === 'set' ? action.value : null
    return saved(display, key)
  }

  /** What a display uses now, or after Apply. A mode can be a word that stands for one. */
  function shown<T>(display: Display, key: Exclude<CollectedKey, 'position'>): T {
    const action = waitingFor(display, key)
    if (action?.kind === 'set') return action.value as T
    const now = { enabled: display.enabled, mode: display.mode, scale: display.scale, transform: display.transform }
    const plain = { enabled: true, mode: null, scale: 1, transform: 'normal' }
    return (action ? plain : now)[key] as T
  }

  const isOn = (display: Display) => shown<boolean>(display, 'enabled')
  const isAutomatic = (display: Display) => !Array.isArray(chosen(display, 'position'))

  function boxOf(display: Display): Box {
    const mode = resolveMode(shown<string | null>(display, 'mode'), display)
    const size = logicalSize(mode, shown(display, 'scale'), shown(display, 'transform'))
    const action = waitingFor(display, 'position')
    const [x, y] = (action?.kind === 'set' ? action.value : display.position) as [number, number]
    return { id: display.name, x, y, ...size }
  }

  /** As soon as one display is moved, the others get positions too, or they would follow it. */
  const isPinned = computed(() =>
    displays.value.some((display) => isOn(display) && waitingFor(display, 'position')?.kind === 'set'),
  )

  /** It gets a position only because another display is moved. */
  const needsPlace = (display: Display) =>
    isPinned.value && isAutomatic(display) && !waitingFor(display, 'position') && !isShared(display)

  const boxes = computed(() => {
    const on = displays.value.filter(isOn)
    const all = on.map(boxOf)
    // Without changes, Umbriel knows best where they are.
    if (changes.size === 0) return all
    const placed = on.filter((display) => !isAutomatic(display) || needsPlace(display))
    return automaticPositions(all, new Set(placed.map(({ name }) => name)))
  })
  const problems = computed(() => problemsOf(boxes.value))

  const waiting = computed(() =>
    displays.value
      .map((display) => ({ display, keys: COLLECTED.filter((key) => waitingFor(display, key)) }))
      .filter(({ keys }) => keys.length > 0),
  )

  function wait(display: Display, key: CollectedKey, action: Action | null) {
    const next = { ...changes.get(display.name) }
    delete next[key]
    if (action) next[key] = action
    if (Object.keys(next).length) changes.set(display.name, next)
    else changes.delete(display.name)
  }

  /** Puts displays at these places, leaving out those that are there already. */
  function arrange(next: Box[]) {
    for (const { id, x, y } of next) {
      const display = find(id)!
      if (isShared(display)) continue
      const isThere = isSame([x, y], display.position) && display.enabled
      wait(display, 'position', isThere ? null : { kind: 'set', value: [x, y] })
    }
  }

  function place(name: string, x: number, y: number) {
    arrange(boxes.value.map((box) => (box.id === name ? { ...box, x, y } : box)))
  }

  function change(display: Display, key: Exclude<CollectedKey, 'position'>, action: Action | null) {
    const before = boxes.value
    const others = before.filter((box) => box.id !== display.name)
    wait(display, key, action)
    if (!isOn(display)) wait(display, 'position', null)
    // Umbriel moves them itself when none has a position.
    if (displays.value.filter(isOn).every(isAutomatic)) return
    const { width, height } = boxOf(display)
    if (key !== 'enabled') return arrange(resized(before, display.name, { width, height }))
    arrange(isOn(display) ? [...others, attach(boxOf(display), others)] : others)
  }

  /** What several displays share changes for all of them. */
  function changeAll(display: Display, key: Exclude<CollectedKey, 'position'>, action: (display: Display) => Action | null) {
    for (const each of sharing(display)) change(each, key, action(each))
  }

  function set(name: string, key: Exclude<CollectedKey, 'position'>, value: JsonValue) {
    const display = find(name)
    if (!display) return
    if (key === 'enabled' && value === false && !displays.value.some((other) => !sharing(display).includes(other) && isOn(other))) {
      config.notice = { kind: 'failed', failure: { code: 'last_display', params: {} } }
      return
    }
    changeAll(display, key, (each) => (isSame(saved(each, key) ?? each[key], value) ? null : { kind: 'set', value }))
  }

  function reset(name: string, key: CollectedKey) {
    const display = find(name)
    if (!display) return
    const action: Action | null = saved(display, key) === null ? null : { kind: 'reset' }
    if (key === 'position') sharing(display).forEach((each) => wait(each, key, action))
    else changeAll(display, key, () => action)
  }

  function placeAutomatically() {
    for (const display of displays.value.filter(isOn)) {
      wait(display, 'position', saved(display, 'position') === null ? null : { kind: 'reset' })
    }
  }

  /** Moves a display to where it touches another one. */
  function reattach(name: string) {
    const box = boxes.value.find((box) => box.id === name)
    if (!box) return
    const { x, y } = attach(box, boxes.value.filter((other) => other !== box))
    place(name, x, y)
  }

  const discard = () => changes.clear()

  async function apply(): Promise<Failure | null> {
    const request: Change[] = []
    const places: [string, [number, number]][] = []
    const isReset = displays.value.some((display) => isOn(display) && waitingFor(display, 'position')?.kind === 'reset')
    const at = new Map(boxes.value.map(({ id, x, y }) => [id, [x, y] as [number, number]]))
    for (const display of displays.value) {
      const { name } = sectionFor(display)
      // Those that share a section wait for the same.
      if (sharing(display)[0] !== display) continue
      const place = at.get(display.name)
      for (const key of COLLECTED) {
        const action = waitingFor(display, key)
        if (action) request.push({ path: ['output', name, key], action })
        else if (key === 'position' && place && needsPlace(display)) request.push({ path: ['output', name, key], action: { kind: 'set', value: place } })
      }
      // A reset is tried as a position too, so the other automatic ones would go beside it.
      if (isReset && place && isAutomatic(display) && !needsPlace(display) && !isShared(display)) places.push([name, place])
    }
    const applied = new Map(changes)
    const labels = waiting.value.map(({ display }) => display.label)
    return config.tryDisplays({ changes: request, places }, labels, () => {
      for (const [name, change] of applied) if (changes.get(name) === change) changes.delete(name)
      void refresh()
    })
  }

  async function refresh() {
    await config.readDisplays()
    // Without an answer from Umbriel there is no reason to forget anything.
    if (!displays.value.length) return
    for (const name of [...changes.keys()]) if (!find(name)) changes.delete(name)
  }

  // Someone may have written the same into the files. During a trial they still say the old.
  watch(
    () => config.state,
    () => {
      if (config.trial) return
      for (const { display, keys } of waiting.value) {
        for (const key of keys) {
          const action = waitingFor(display, key)!
          const now = saved(display, key)
          if (action.kind === 'set' ? isSame(action.value, now) : now === null) wait(display, key, null)
        }
      }
    },
  )

  return {
    displays,
    selected,
    select: (name: string) => (selectedName.value = name),
    boxes,
    problems,
    waiting,
    others,
    sectionFor,
    chosen,
    shown,
    isOn,
    isAutomatic,
    isShared,
    sharing,
    waitingFor,
    isMoved: (display: Display) => waitingFor(display, 'position')?.kind === 'set',
    place,
    reattach,
    set,
    reset,
    placeAutomatically,
    discard,
    apply,
    refresh,
    choose: (name: string, choice: 'monitor' | 'port') => choices.set(name, choice),
    choiceOf: (name: string) => choices.get(name) ?? 'monitor',
  }
})
