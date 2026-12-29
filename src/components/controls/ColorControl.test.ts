import ColorControl from '@/components/controls/ColorControl.vue'
import { createAppI18n } from '@/i18n'
import { buildSections } from '@/lib/sections'
import { makeState } from '@/test/state'
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import { ColorAreaRoot, ColorSliderRoot } from 'reka-ui'

enableAutoUnmount(afterEach)
afterEach(() => vi.useRealTimers())

const settings = buildSections(makeState(), 'en').flatMap(({ cards }) => cards.flatMap((card) => card.settings))
const setting = settings.find(({ control }) => control === 'color')!

function open(value = '#7aa3ff80') {
  const wrapper = mount(ColorControl, {
    props: { setting, value, disabled: false, onChange: () => {} },
    attachTo: document.body,
    global: { plugins: [createAppI18n('en')] },
  })
  const changes = () => (wrapper.emitted('change') ?? []).map(([color]) => String(color).toLowerCase())
  const channel = (name: string) =>
    wrapper.findAllComponents(ColorSliderRoot).find((slider) => slider.props('channel') === name)!
  return { wrapper, field: wrapper.find('input'), changes, channel }
}

test('the swatch opens a picker', async () => {
  const { wrapper, channel } = open()
  expect(wrapper.findComponent(ColorAreaRoot).exists()).toBe(false)
  await wrapper.find('button').trigger('click')
  await flushPromises()
  expect(wrapper.findComponent(ColorAreaRoot).exists()).toBe(true)
  expect(channel('hue').exists() && channel('alpha').exists()).toBe(true)
})

test('one drag is one change', async () => {
  const { wrapper, field, changes } = open()
  await wrapper.find('button').trigger('click')
  await flushPromises()
  const area = wrapper.findComponent(ColorAreaRoot)
  area.element.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true }))
  for (const color of ['#11111180', '#22222280', '#33333380']) area.vm.$emit('update:modelValue', color)
  await flushPromises()
  expect(field.element.value).toBe('#33333380')
  expect(changes()).toEqual([])
  area.vm.$emit('changeEnd', '#33333380')
  expect(changes()).toEqual(['#33333380'])
})

test('changing the hue keeps the opacity, and keys save after a pause', async () => {
  vi.useFakeTimers()
  const { wrapper, changes, channel } = open()
  await wrapper.find('button').trigger('click')
  await vi.advanceTimersByTimeAsync(10)
  const thumb = channel('hue').find('[role=slider]')
  await thumb.trigger('keydown', { key: 'ArrowRight' })
  await thumb.trigger('keydown', { key: 'ArrowRight' })
  expect(changes()).toEqual([])
  await vi.advanceTimersByTimeAsync(500)
  expect(changes()).toHaveLength(1)
  expect(changes()[0]).toMatch(/^#[\da-f]{6}80$/)
  expect(changes()[0]).not.toBe('#7aa3ff80')
})

test('the field takes hex colors only', async () => {
  const { wrapper, field, changes } = open()
  for (const color of ['#abc', '#aabbcc', '#aabbccdd', 'red', '#12']) {
    await field.setValue(color)
    await field.trigger('keydown', { key: 'Enter' })
  }
  expect(changes()).toEqual(['#aabbcc', '#aabbcc', '#aabbccdd'])
  expect(wrapper.find('[role=alert]').text()).toContain('#7aa3ff')
})
