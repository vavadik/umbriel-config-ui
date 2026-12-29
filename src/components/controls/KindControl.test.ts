import { Select } from '@/components/ui/select'
import { makeSetting, openControl } from '@/test/control'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'

enableAutoUnmount(afterEach)

const workspace = makeSetting({ type: 'int_or_string', min: 1, max: 64 })
const inventory = makeSetting({
  type: 'int_or_string_array',
  values: ['dynamic', 'global'],
  min: 1,
  max: 64,
  default: 'dynamic',
})

async function pick(control: ReturnType<typeof openControl>, kind: string) {
  control.wrapper.getComponent(Select).vm.$emit('update:modelValue', kind)
  await flushPromises()
}

test('a number and a name that looks like one are different kinds', () => {
  expect(openControl(workspace, 3).button('Thing: kind').text()).toBe('Position')
  expect(openControl(workspace, '3').button('Thing: kind').text()).toBe('Name')
})

test('switching saves nothing until there is a value', async () => {
  const control = openControl(workspace, 3)
  await pick(control, 'text')
  expect(control.saved).toEqual([])
  expect(control.field('Thing').element.value).toBe('')
  await control.field('Thing').setValue('mail')
  await control.field('Thing').trigger('blur')
  expect(control.saved).toEqual(['mail'])
  await pick(control, 'number')
  await control.field('Thing').setValue('70')
  await control.field('Thing').trigger('blur')
  expect(control.saved).toEqual(['mail'])
  await control.field('Thing').setValue('7')
  await control.field('Thing').trigger('blur')
  expect(control.saved).toEqual(['mail', 7])
})

test('words save at once, and names are a list', async () => {
  const control = openControl(inventory, 'dynamic')
  expect(control.button('Thing: kind').text()).toBe('dynamic')
  await pick(control, 'global')
  expect(control.saved).toEqual(['global'])
  await pick(control, 'list')
  await control.button('Add').trigger('click')
  await control.field('Thing: new entry').setValue('web')
  await control.field('Thing: new entry').trigger('blur')
  expect(control.saved).toEqual(['global', ['web']])
  expect(control.button('Thing: kind').text()).toBe('Names')
})
