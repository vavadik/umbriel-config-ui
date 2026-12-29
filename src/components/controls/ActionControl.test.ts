import type { ActionInfo } from '@/bindings/ActionInfo'
import { makeSetting, openControl } from '@/test/control'
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'

afterEach(clearMocks)
// Runs before the mocks go.
enableAutoUnmount(afterEach)

const actions: ActionInfo[] = [
  { name: 'spawn', group: 'Apps', arguments: '<cmd...>', description: 'Run a command' },
  { name: 'window-close', group: 'Windows', arguments: '[<window-id>]', description: 'Close a window' },
  { name: 'overview-close', group: 'Overview', arguments: '', description: 'Hide the overview' },
  { name: 'scratchpad-focus', group: 'Scratchpad', arguments: '<name>', description: 'Focus a scratchpad' },
]

let asked: string[][] = []

async function open(value: string | null, list = actions) {
  asked = []
  mockIPC((command, payload) => {
    if (command === 'list_actions') return list
    if (command === 'suggest_arguments') {
      const { words } = payload as { words: string[] }
      asked.push(words)
      return words[0] === 'scratchpad-focus' && words.length === 2 ? ['notes', 'music'] : []
    }
  })
  const setting = makeSetting({ path: 'hot_corners.top_left.action', format: 'action' })
  const control = openControl(setting, value)
  await flushPromises()
  return control
}

const options = () => [...document.querySelectorAll<HTMLElement>('[role=option]')]

async function search(text: string) {
  const input = document.querySelector<HTMLInputElement>('[data-slot=popover-content] input')!
  input.value = text
  input.dispatchEvent(new Event('input', { bubbles: true }))
  await flushPromises()
}

async function pick(control: Awaited<ReturnType<typeof open>>, name: string) {
  await control.button('Thing').trigger('click')
  await flushPromises()
  options().find((option) => option.textContent!.includes(name))!.click()
  await flushPromises()
}

test('shows the action with its description', async () => {
  const { wrapper, button } = await open('window-close')
  expect(button('Thing').text()).toBe('window-close')
  expect(wrapper.text()).toContain('Close a window')
})

test('search finds words of the name and the description', async () => {
  const { button } = await open(null)
  await button('Thing').trigger('click')
  await flushPromises()
  await search('hide over')
  expect(options()[0]!.textContent).toContain('overview-close')
  await search('close window')
  expect(options()[0]!.textContent).toContain('window-close')
})

test('an action without required arguments is saved at once', async () => {
  const control = await open('spawn a')
  await pick(control, 'overview-close')
  await pick(control, 'window-close')
  expect(control.saved).toEqual(['overview-close', 'window-close'])
})

test('one with required arguments waits for them', async () => {
  const control = await open(null)
  await pick(control, 'scratchpad-focus')
  expect(control.saved).toEqual([])
  const field = control.field('Thing: arguments')
  expect(field.attributes('placeholder')).toBe('<name>')
  await field.trigger('focus')
  await flushPromises()
  expect(asked).toEqual([['scratchpad-focus', '']])
  await control.button('music').trigger('click')
  expect(control.saved).toEqual(['scratchpad-focus music'])
})

test('suggestions follow what is typed', async () => {
  const control = await open('scratchpad-focus x')
  const field = control.field('Thing: arguments')
  await field.trigger('focus')
  await field.setValue('no')
  await flushPromises()
  expect(control.button('notes')).toBeDefined()
  expect(control.button('music')).toBeUndefined()
})

test('a command stays exactly as typed', async () => {
  const control = await open('spawn  sh -c "a  b" ')
  const field = control.field('Thing: arguments')
  expect(field.element.value).toBe(' sh -c "a  b" ')
  await field.setValue('sh -c "echo \'x  y\'"')
  await field.trigger('blur')
  expect(control.saved).toEqual(['spawn sh -c "echo \'x  y\'"'])
})

test('required arguments cannot be emptied', async () => {
  const control = await open('spawn a')
  const field = control.field('Thing: arguments')
  await field.setValue('  ')
  await field.trigger('blur')
  expect(control.saved).toEqual([])
  expect(field.element.value).toBe('a')
})

test('an action the list does not know can be edited', async () => {
  const control = await open('brand-new 1 2')
  expect(control.button('Thing').text()).toBe('brand-new')
  const field = control.field('Thing: arguments')
  await field.setValue('3')
  await field.trigger('blur')
  await control.button('Thing').trigger('click')
  await flushPromises()
  await search('other-new 4')
  options().at(-1)!.click()
  await flushPromises()
  expect(control.saved).toEqual(['brand-new 3', 'other-new 4'])
})

test('without a list it is plain text', async () => {
  const control = await open('window-close', [])
  await control.field('Thing').setValue('overview-close')
  await control.field('Thing').trigger('blur')
  expect(control.saved).toEqual(['overview-close'])
})

test('it can be cleared', async () => {
  const control = await open('window-close')
  await pick(control, 'Not set')
  expect(control.saved).toEqual([null])
})
