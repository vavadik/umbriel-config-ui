<script setup lang="ts">
import type { Display } from '@/bindings/Display'
import PointControl from '@/components/controls/PointControl.vue'
import SwitchControl from '@/components/controls/SwitchControl.vue'
import SettingRow from '@/components/settings/SettingRow.vue'
import { HIGHEST, modeChoices, modeParts, resolveMode } from '@/lib/displays'
import { numberProblem, readNumber } from '@/lib/numbers'
import type { Setting } from '@/lib/sections'
import { COLLECTED, useDisplaysStore, type CollectedKey } from '@/stores/displays'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import ChoiceField, { type Choice } from './ChoiceField.vue'

/** Settings that wait for Apply, and others of the same group. */
const props = defineProps<{ display: Display; settings: Setting[] }>()
const { t, te } = useI18n()
const store = useDisplaysStore()

const keyOf = (setting: Setting) => setting.path[2]!
const isCollected = (key: string): key is CollectedKey => (COLLECTED as readonly string[]).includes(key)
const box = computed(() => store.boxes.find(({ id }) => id === props.display.name))
/** A display that is off has no place. */
const rows = computed(() => props.settings.filter((setting) => keyOf(setting) !== 'position' || box.value))

function badges(key: CollectedKey): string[] {
  const isAutomatic = key === 'position' && store.isAutomatic(props.display)
  return [
    ...(isAutomatic ? [t('displays.isAutomatic')] : []),
    ...(store.waitingFor(props.display, key) ? [t('displays.waiting')] : []),
  ]
}

const AUTOMATIC = 'automatic'

const keyword = computed(() => HIGHEST.find((word) => word === store.chosen(props.display, 'mode')) ?? null)
/** What the config asks for, also when the display uses something else. */
const mode = computed(() => {
  const chosen = keyword.value ? null : (store.chosen(props.display, 'mode') as string | null)
  const text = chosen ?? resolveMode(store.shown<string | null>(props.display, 'mode'), props.display)
  return modeParts(text) ?? { resolution: text, rate: null }
})
const modes = computed(() => modeChoices(props.display.modes))

const resolutions = computed<Choice[]>(() => {
  const all = [...new Set([...modes.value.map(({ resolution }) => resolution), mode.value.resolution])]
  return [
    ...all.filter(Boolean).map((value) => ({ value, label: value.replace('x', ' × ') })),
    ...HIGHEST.map((value) => ({ value, label: t(`displays.${value}`) })),
  ]
})
const rates = computed<Choice[]>(() => {
  const { resolution, rate } = mode.value
  const listed = modes.value.find((choice) => choice.resolution === resolution)?.rates ?? []
  const all = [...new Set([...listed, ...(rate ? [rate] : [])])].map((value) => ({ value, label: t('displays.hertz', { rate: value }) }))
  return rate && !keyword.value ? all : [{ value: AUTOMATIC, label: t('displays.automaticRate') }, ...all]
})

const customMode = computed(() => ({
  label: t('displays.custom'),
  text: mode.value.resolution + (mode.value.rate ? `@${mode.value.rate}` : ''),
  read: (text: string) => {
    const value = text.toLowerCase().replace(/\s|hz/g, '').replace('×', 'x')
    return modeParts(value) ? { value } : { error: t('displays.invalidMode') }
  },
}))

function chooseResolution(value: string) {
  const rate = modes.value.find(({ resolution }) => resolution === value)?.rates[0]
  store.set(props.display.name, 'mode', rate ? `${value}@${rate}` : value)
}

function chooseRate(rate: string) {
  store.set(props.display.name, 'mode', rate === AUTOMATIC ? mode.value.resolution : `${mode.value.resolution}@${rate}`)
}

const SCALES = [1, 1.25, 1.5, 1.75, 2, 2.5, 3]
const percent = (scale: number) => Math.round(scale * 10000) / 100
const scale = computed(() => store.shown<number>(props.display, 'scale'))
const scales = computed<Choice[]>(() =>
  [...new Set([...SCALES, scale.value])]
    .sort((a, b) => a - b)
    .map((value) => ({ value: String(value), label: t('displays.percent', { value: percent(value) }) })),
)

const customScale = (setting: Setting) => ({
  label: t('displays.custom'),
  text: String(percent(scale.value)),
  read: (text: string) => {
    const { min, max } = setting.option
    const number = readNumber(text.replace('%', ''))
    const inPercent = { ...setting.option, min: min && percent(min), max: max && percent(max) }
    const problem = numberProblem(number, inPercent)
    return problem ? { error: t(`setting.invalid.${problem.key}`, problem.params) } : { value: String(number / 100) }
  },
})

function transforms(setting: Setting): Choice[] {
  const current = store.shown<string>(props.display, 'transform')
  return [...new Set([...(setting.option.values ?? []), current])].map((value) => ({
    value,
    label: te(`displays.transforms.${value}`) ? t(`displays.transforms.${value}`) : value,
  }))
}

const named = (setting: Setting, key: 'resolution' | 'rate'): Setting => ({
  ...setting,
  description: {
    ...setting.description,
    label: t(`displays.${key}`),
    description: t(`displays.${key}Help`),
  },
  // The file name and Reset are about both, so one row has them.
  ...(key === 'rate' && { origin: null, overridden: false }),
})

const reset = (key: CollectedKey) =>
  store.waitingFor(props.display, key)?.kind === 'reset' ? null : () => store.reset(props.display.name, key)

function move(point: unknown) {
  if (point === null) return store.reset(props.display.name, 'position')
  const [x, y] = point as [number, number]
  store.place(props.display.name, x, y)
}
</script>

<template>
  <template v-for="setting in rows" :key="setting.path.join('\n')">
    <template v-if="keyOf(setting) === 'mode'">
      <SettingRow :setting="named(setting, 'resolution')" :badges="badges('mode')" :reset="reset('mode')">
        <template #control="{ disabled }">
          <ChoiceField
            :label="t('displays.resolution')"
            :value="keyword ?? mode.resolution"
            :choices="resolutions"
            :custom="customMode"
            :disabled="disabled"
            @change="chooseResolution"
          />
        </template>
      </SettingRow>
      <SettingRow :setting="named(setting, 'rate')">
        <template #control="{ disabled }">
          <ChoiceField
            :label="t('displays.rate')"
            :value="keyword ? AUTOMATIC : (mode.rate ?? AUTOMATIC)"
            :choices="rates"
            :disabled="disabled || !!keyword"
            @change="chooseRate"
          />
        </template>
      </SettingRow>
    </template>
    <SettingRow v-else-if="isCollected(keyOf(setting))" :setting="setting" :badges="badges(keyOf(setting) as CollectedKey)" :reset="reset(keyOf(setting) as CollectedKey)">
      <template #control="{ disabled }">
        <SwitchControl
          v-if="keyOf(setting) === 'enabled'"
          :setting="setting"
          :value="store.isOn(display)"
          :disabled="disabled"
          @change="(on) => store.set(display.name, 'enabled', on as boolean)"
        />
        <ChoiceField
          v-else-if="keyOf(setting) === 'scale'"
          :label="setting.description.label"
          :value="String(scale)"
          :choices="scales"
          :custom="customScale(setting)"
          :disabled="disabled"
          @change="(value) => store.set(display.name, 'scale', Number(value))"
        />
        <ChoiceField
          v-else-if="keyOf(setting) === 'transform'"
          :label="setting.description.label"
          :value="store.shown(display, 'transform')"
          :choices="transforms(setting)"
          :disabled="disabled"
          @change="(value) => store.set(display.name, 'transform', value)"
        />
        <PointControl v-else-if="box" :setting="setting" :value="[box.x, box.y]" :disabled="disabled || store.isShared(display)" @change="move" />
      </template>
    </SettingRow>
    <SettingRow v-else :setting="setting" />
  </template>
</template>
