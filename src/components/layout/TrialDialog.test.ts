import type { AppMessage } from '@/bindings/AppMessage'
import type { TrialEnd } from '@/bindings/TrialEnd'
import type { TrialSubject } from '@/bindings/TrialSubject'
import type { UndoLabel } from '@/bindings/UndoLabel'
import App from '@/App.vue'
import { Select } from '@/components/ui/select'
import { createAppI18n } from '@/i18n'
import { defaultValues, makeState, setValue } from '@/test/state'
import { emit } from '@tauri-apps/api/event'
import { clearMocks, mockIPC, mockWindows } from '@tauri-apps/api/mocks'
import { useConfigStore } from '@/stores/config'
import { enableAutoUnmount, mount } from '@vue/test-utils'
import { createPinia } from 'pinia'

beforeEach(() => vi.useFakeTimers())
// The last one runs first, and unmounting still needs the mocks.
afterEach(() => vi.useRealTimers())
afterEach(clearMocks)
enableAutoUnmount(afterEach)

const path = ['output', 'DP-1', 'transform']
const settle = () => vi.advanceTimersByTimeAsync(20)

async function open({ leftover = null as TrialSubject | null | (() => TrialSubject | null), refuse = null as AppMessage | null, undo = null as UndoLabel | null, overridden = [] as string[][] } = {}) {
  const calls: [string, unknown][] = []
  let broken = false
  const values = setValue(defaultValues(), ['output', 'DP-1'], { transform: 'normal', vrr: 'on' })
  const state = makeState({ values, undo, overridden })
  mockWindows('main')
  mockIPC(
    (command, payload) => {
      if (command === 'load_config') {
        if (broken) throw { code: 'umbriel_not_running', params: {} }
        return state
      }
      if (command === 'current_theme') return null
      if (command === 'leftover_trial') return typeof leftover === 'function' ? leftover() : leftover
      if (command === 'list_displays' || command === 'list_actions') return []
      calls.push([command, payload])
      if (command === 'start_trial') {
        if (refuse) throw refuse
        return { kind: 'trial', value: { id: 7, subject: { kind: 'setting', path }, seconds: 15 } }
      }
      if (command === 'apply_import') return { kind: 'trial', value: { id: 7, subject: { kind: 'import' }, seconds: 15 } }
      if (command === 'try_displays') return { kind: 'trial', value: { id: 7, subject: { kind: 'displays' }, seconds: 15 } }
      if (command === 'clear_override') return { kind: 'trial', value: { id: 7, subject: { kind: 'setting', path }, seconds: 15 } }
      if (command === 'undo_save') return { kind: 'trial', value: { id: 7, subject: { kind: 'undo' }, seconds: 15 } }
      if (command === 'keep_trial') return { state, applied: true }
      return state
    },
    { shouldMockEvents: true },
  )
  const app = mount(App, { attachTo: document.body, global: { plugins: [createPinia(), createAppI18n('en')] } })
  await settle()
  await app.findAll('nav button').find((button) => button.text() === 'Displays')!.trigger('click')
  await settle()
  const rotation = () => app.findAllComponents(Select).find((select) => select.text().match(/normal|90|180/))!
  const rotate = async () => {
    rotation().vm.$emit('update:modelValue', '90')
    await settle()
  }
  const end = async (end: TrialEnd, id = 7) => {
    await emit('trial-ended', { id, end })
    await settle()
  }
  const breakDown = () => (broken = true)
  return { app, calls, rotate, rotation, end, breakDown }
}

const dialog = () => document.querySelector<HTMLElement>('[role=alertdialog]')
const press = (text: string) =>
  [...dialog()!.querySelectorAll('button')].find((button) => button.textContent!.trim() === text)!.click()

test('a risky setting is tried, not saved, and shows how much time is left', async () => {
  const { calls, rotate, rotation } = await open()
  await rotate()
  expect(calls).toEqual([['start_trial', { change: { path, action: { kind: 'set', value: '90' } } }]])
  expect(rotation().text()).toContain('90')
  expect(dialog()!.textContent).toContain('Keep this display setting?')
  expect(dialog()!.textContent).toContain('15 seconds')
  expect(document.activeElement!.textContent!.trim()).toBe('Go back')

  // Screen readers would never finish a sentence if every second was announced.
  const announced = new Set<string>()
  for (let second = 0; second < 14; second++) {
    announced.add(dialog()!.querySelector('[role=status]')!.textContent!.trim())
    await vi.advanceTimersByTimeAsync(1000)
  }
  expect([...announced].map((text) => text.match(/\d+/)![0])).toEqual(['15', '10', '5'])
  expect(dialog()!.textContent).toContain('1 second')
})

test('Keep saves it', async () => {
  const { app, calls, rotate, end } = await open()
  await rotate()
  press('Keep')
  await end({ kind: 'kept' })
  expect(calls.at(-1)).toEqual(['keep_trial', { id: 7 }])
  expect(dialog()).toBeNull()
  expect(app.find('[data-notice]').text()).toContain('Saved')
})

test('Go back, Escape and a click outside go back', async () => {
  for (const leave of [
    () => press('Go back'),
    () => document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })),
    () => document.querySelector('[data-slot=alert-dialog-overlay]')!.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true })),
  ]) {
    const { app, calls, rotate, rotation, end } = await open()
    await rotate()
    leave()
    await settle()
    expect(calls.slice(1)).toEqual([['revert_trial', { id: 7 }]])
    await end({ kind: 'reverted' })
    expect(dialog()).toBeNull()
    expect(rotation().text()).toContain('normal')
    app.unmount()
  }
})

test('when time is up, the window closes and says what happened', async () => {
  const { app, rotate, rotation, end } = await open()
  await rotate()
  await end({ kind: 'timed_out' }, 6)
  expect(dialog()).not.toBeNull()
  await end({ kind: 'timed_out' })
  expect(dialog()).toBeNull()
  expect(app.find('[data-notice]').text()).toContain('The old setting is back')
  expect(rotation().text()).toContain('normal')
})

test('says when the old setting could not be restored', async () => {
  const { app, rotate, end } = await open()
  await rotate()
  await end({ kind: 'failed', message: { code: 'trial_not_reverted', params: { path: path.join('.') } } })
  expect(dialog()).toBeNull()
  expect(app.find('[data-notice]').text()).toContain("couldn't be restored")
  await vi.advanceTimersByTimeAsync(20_000)
  expect(app.find('[data-notice]').exists()).toBe(true)
})

test('a refused value is explained in its row', async () => {
  const { app, rotate, rotation } = await open({ refuse: { code: 'last_display', params: {} } })
  await rotate()
  expect(dialog()).toBeNull()
  expect(app.find('main [role=alert]').text()).toContain("last display can't be turned off")
  expect(rotation().text()).toContain('normal')
})

test('offers to clear what a killed app left behind', async () => {
  const { app, calls } = await open({ leftover: { kind: 'setting', path } })
  await vi.advanceTimersByTimeAsync(20_000)
  const notice = app.find('[data-notice]')
  expect(notice.text()).toContain('output.DP-1.transform')
  await notice.findAll('button').find((button) => button.text() === 'Go back')!.trigger('click')
  await settle()
  expect(calls).toEqual([['clear_leftover', {}]])
  expect(app.find('[data-notice]').exists()).toBe(false)
})

test.each([
  ['kept', () => press('Keep'), 'Undone: '],
  ['reverted', () => press('Go back'), null],
  ['timed_out', () => {}, "Nothing was undone, because you didn't choose Keep"],
] as const)('an undo that changes a display is tried too: %s', async (ending, act, text) => {
  const { app, end } = await open({ undo: { kind: 'settings', paths: [path] } })
  await app.get('header [data-undo]').trigger('click')
  await settle()
  expect(dialog()!.textContent).toContain('Keep the undone display settings?')
  expect(app.find('[data-notice]').exists()).toBe(false)
  act()
  await end({ kind: ending })
  expect(dialog()).toBeNull()
  const notice = app.find('[data-notice]')
  if (text) expect(notice.text()).toContain(text)
  else expect(notice.exists()).toBe(false)
})

test('a failed reload does not hide the countdown', async () => {
  const { app, rotate, breakDown, calls } = await open()
  await rotate()
  breakDown()
  await useConfigStore().load()
  await settle()
  expect(app.text()).toContain("Umbriel isn't running")
  press('Keep')
  await settle()
  expect(calls.at(-1)).toEqual(['keep_trial', { id: 7 }])
})

test('closing the offer leaves the setting as it is', async () => {
  const { app, calls } = await open({ leftover: { kind: 'setting', path } })
  await app.find('[data-notice] [aria-label=Close]').trigger('click')
  await settle()
  expect(calls).toEqual([['forget_leftover', {}]])
  expect(app.find('[data-notice]').exists()).toBe(false)
})

test('the offer stays until it is answered', async () => {
  const { app, calls } = await open({ leftover: { kind: 'setting', path } })
  const config = useConfigStore()
  config.notice = { kind: 'exported', target: '/x.tar.gz' }
  await settle()
  const notices = () => app.findAll('[data-notice]').map((notice) => notice.text())
  expect(notices()).toHaveLength(2)
  expect(notices()[0]).toContain('output.DP-1.transform')
  await vi.advanceTimersByTimeAsync(20_000)
  expect(notices()).toHaveLength(1)
  await app.findAll('[data-notice] button').find((button) => button.text() === 'Go back')!.trigger('click')
  await settle()
  expect(calls).toEqual([['clear_leftover', {}]])
  expect(notices()).toEqual([])
})

test('a new countdown takes the place of an old offer', async () => {
  const offers = [{ kind: 'setting' as const, path }]
  const { app, rotate, end } = await open({ leftover: () => offers.pop() ?? null })
  expect(app.find('[data-notice]').exists()).toBe(true)
  await rotate()
  press('Go back')
  await end({ kind: 'reverted' })
  expect(app.find('[data-notice]').exists()).toBe(false)
})

test('an import is tried too, and no row waits for it afterwards', async () => {
  for (const [ending, act, text] of [
    ['kept', () => press('Keep'), 'Saved: the imported config'],
    ['reverted', () => press('Go back'), null],
    ['timed_out', () => {}, 'The old settings are back'],
  ] as const) {
    const { app, end, rotation } = await open()
    void useConfigStore().applyImport(3, 'import')
    await settle()
    expect(dialog()!.textContent).toContain('Keep the imported settings?')
    act()
    await end({ kind: ending })
    expect(dialog()).toBeNull()
    expect(rotation().text()).toContain('normal')
    const notice = app.find('[data-notice]')
    if (text) expect(notice.text()).toContain(text)
    else expect(notice.exists()).toBe(false)
    app.unmount()
  }
})

test.each([
  ['import', 'the imported config'],
  ['restore', 'the restored backup'],
  ['undo', 'the undone display settings'],
] as const)('offers to go back after an unfinished %s', async (kind, name) => {
  const { app } = await open({ leftover: { kind } })
  expect(app.get('[data-notice]').text()).toContain(name)
})

test('several display settings can be tried together', async () => {
  const { app, calls, end } = await open()
  const config = useConfigStore()
  await config.tryDisplays({ changes: [{ path, action: { kind: 'set', value: '90' } }], places: [] }, ['Rotation'])
  await settle()
  expect(dialog()!.textContent).toContain('Keep these display settings?')
  expect(calls.at(-1)![0]).toBe('try_displays')
  await end({ kind: 'timed_out' })
  expect(dialog()).toBeNull()
  expect(app.text()).toContain('The old display settings are back.')
})

test('clearing a temporary display setting can start the countdown', async () => {
  const { calls } = await open({ overridden: [path] })
  const config = useConfigStore()
  const setting = config.sections.flatMap((section) => section.cards).flatMap((card) => card.settings)
    .find((setting) => setting.path.join('.') === path.join('.'))!
  await config.clearOverride(setting)
  await settle()
  expect(calls).toEqual([['clear_override', { path }]])
  expect(dialog()!.textContent).toContain('Keep this display setting?')
})
