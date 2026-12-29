import { Select } from '@/components/ui/select'
import { makeSetting, openControl } from '@/test/control'
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'

afterEach(clearMocks)
enableAutoUnmount(afterEach)

const displays = [
  { name: 'DP-1', config_name: 'Acme Wide 27', description: 'Acme Wide 27', modes: ['2560x1440@143.855', '800x600'] },
]
const mode = (name: string) =>
  makeSetting({ path: 'output.<name>.mode', type: 'string', format: 'output_mode' }, { path: ['output', name, 'mode'] })

test('offers the modes of a connected display, and keeps an unusual one', async () => {
  mockIPC((command) => (command === 'list_displays' ? displays : undefined))
  const control = openControl(mode('Acme Wide 27'), '2560x1440@144')
  await flushPromises()
  await control.wrapper.get('[role=combobox]').trigger('keydown', { key: 'Enter' })
  await flushPromises()
  const options = [...document.querySelectorAll('[role=option]')].map((option) => option.textContent)
  expect(options).toEqual(['Not set', '2560x1440@143.855', '800x600', '2560x1440@144'])
  control.wrapper.getComponent(Select).vm.$emit('update:modelValue', '800x600')
  expect(control.saved).toEqual(['800x600'])
})

test('is plain text for another display', async () => {
  mockIPC((command) => (command === 'list_displays' ? displays : undefined))
  const control = openControl(mode('DP-9'))
  await flushPromises()
  expect(control.wrapper.findComponent(Select).exists()).toBe(false)
  expect(control.field('Thing').element.value).toBe('')
})
