import RecordDialog from '@/components/keybinds/RecordDialog.vue'
import { createAppI18n } from '@/i18n'
import { click, outside } from '@/test/app'
import { emit } from '@tauri-apps/api/event'
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'

beforeEach(() => void vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] }))
afterEach(() => {
  clearMocks()
  vi.useRealTimers()
})
// Runs before the mocks go.
enableAutoUnmount(afterEach)

async function open(onStart?: () => void) {
  const calls: string[] = []
  mockIPC(
    (command) => {
      calls.push(command)
      if (command === 'start_recording') onStart?.()
    },
    { shouldMockEvents: true },
  )
  const wrapper = mount(RecordDialog, {
    props: { open: false, modKey: 'Super', 'onUpdate:open': (open: boolean) => void wrapper.setProps({ open }) },
    attachTo: document.body,
    global: { plugins: [createAppI18n('en')] },
  })
  await wrapper.setProps({ open: true })
  await flushPromises()
  return { wrapper, calls }
}

const dialog = () => document.querySelector('[role=dialog], [role=alertdialog]')

test('shows the held modifiers and gives back the chord', async () => {
  const { wrapper, calls } = await open()
  expect(calls).toContain('start_recording')
  await emit('recording-step', ['Super', 'Shift'])
  await flushPromises()
  expect(dialog()!.textContent).toContain('Mod+Shift+…')
  await emit('recording-ended', 'Super+Shift+K')
  await flushPromises()
  expect(wrapper.emitted('record')).toEqual([['Mod+Shift+K']])
  expect(dialog()).toBeNull()
})

test('ends without a chord when Rust says so', async () => {
  const { wrapper } = await open()
  await emit('recording-ended', null)
  await flushPromises()
  expect(wrapper.emitted('record')).toBeUndefined()
  expect(dialog()).toBeNull()
})

test('offers a text field when no key arrives', async () => {
  const { wrapper } = await open()
  vi.advanceTimersByTime(9_000)
  await flushPromises()
  expect(dialog()!.textContent).not.toContain('No key arrived')
  vi.advanceTimersByTime(2_000)
  await flushPromises()
  expect(dialog()!.textContent).toContain('No key arrived')
  const input = dialog()!.querySelector('input')!
  input.value = 'super+k'
  input.dispatchEvent(new Event('input'))
  await flushPromises()
  await click(outside('Use'))
  expect(wrapper.emitted('record')).toEqual([['Mod+k']])
})

test('a held key keeps the text field away', async () => {
  await open()
  await emit('recording-step', ['Super'])
  vi.advanceTimersByTime(12_000)
  await flushPromises()
  expect(dialog()!.textContent).not.toContain('No key arrived')
})

test('says when the keyboard is refused', async () => {
  await open(() => { throw { code: 'recording_refused', params: {} } })
  expect(dialog()!.querySelector('[role=alert]')!.textContent).toContain('keyboard')
  expect(dialog()!.querySelector('input')).not.toBeNull()
})

describe('gives the keyboard back', () => {
  const stops = (calls: string[]) => calls.filter((call) => call === 'stop_recording').length

  test('on Cancel', async () => {
    const { calls } = await open()
    await click(outside('Cancel'))
    expect(stops(calls)).toBeGreaterThan(0)
    expect(dialog()).toBeNull()
  })

  test('when the window loses focus', async () => {
    const { calls } = await open()
    window.dispatchEvent(new Event('blur'))
    await flushPromises()
    expect(stops(calls)).toBeGreaterThan(0)
    expect(dialog()).toBeNull()
  })

  test('when the component goes away', async () => {
    const { wrapper, calls } = await open()
    wrapper.unmount()
    await flushPromises()
    expect(stops(calls)).toBeGreaterThan(0)
  })

  test('even when it goes away while starting', async () => {
    const { wrapper, calls } = await open()
    await wrapper.setProps({ open: false })
    void wrapper.setProps({ open: true })
    wrapper.unmount()
    await flushPromises()
    expect(calls.at(-1)).toBe('stop_recording')
  })
})
