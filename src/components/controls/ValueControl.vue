<script setup lang="ts">
import type { ControlKind, Setting } from '@/lib/sections'
import { computed, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import ActionControl from './ActionControl.vue'
import ChordControl from './ChordControl.vue'
import ChecksControl from './ChecksControl.vue'
import ColorControl from './ColorControl.vue'
import CurveControl from './CurveControl.vue'
import FormControl from './FormControl.vue'
import KindControl from './KindControl.vue'
import ListControl from './ListControl.vue'
import MenuControl from './MenuControl.vue'
import ModeControl from './ModeControl.vue'
import NameControl from './NameControl.vue'
import NumberControl from './NumberControl.vue'
import PathControl from './PathControl.vue'
import PointControl from './PointControl.vue'
import RawControl from './RawControl.vue'
import SwitchControl from './SwitchControl.vue'
import TextControl from './TextControl.vue'
import TomlControl from './TomlControl.vue'

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
/** `toml` is for values that only TOML can express. */
const emit = defineEmits<{ change: [value: unknown]; toml: [text: string] }>()
const { t } = useI18n()

type Test = (value: unknown) => boolean
const is = (type: string): Test => (value) => typeof value === type
const isText = is('string')
const isNumber = is('number')
const isPlain: Test = (value) => isText(value) || isNumber(value)
const isListOf = (test: Test): Test => (value) => Array.isArray(value) && value.every(test)
const isTable: Test = (value) => typeof value === 'object' && !Array.isArray(value)

/** Each control with the values it can show. */
const controls: Record<ControlKind, { component: Component; accepts: Test }> = {
  switch: { component: SwitchControl, accepts: is('boolean') },
  number: { component: NumberControl, accepts: isNumber },
  menu: { component: MenuControl, accepts: isText },
  text: { component: TextControl, accepts: isText },
  color: { component: ColorControl, accepts: isText },
  action: { component: ActionControl, accepts: isText },
  chord: { component: ChordControl, accepts: isText },
  name: { component: NameControl, accepts: isText },
  path: { component: PathControl, accepts: isText },
  mode: { component: ModeControl, accepts: isText },
  list: {
    component: ListControl,
    accepts: (value) => {
      const { type } = props.setting.option
      const isEntry = type.includes('string') ? isText : isNumber
      return isListOf(isEntry)(value) || (type.startsWith('string_or') && isText(value))
    },
  },
  checks: { component: ChecksControl, accepts: (value) => isText(value) || isListOf(isText)(value) },
  point: {
    component: PointControl,
    accepts: (value) => isListOf(isNumber)(value) && (value as unknown[]).length === 2,
  },
  bezier: {
    component: CurveControl,
    accepts: (value) => {
      const isInside = (x: unknown) => (x as number) >= 0 && (x as number) <= 1
      return isListOf(isNumber)(value) && (value as unknown[]).length === 4 && [0, 2].every((at) => isInside((value as unknown[])[at]))
    },
  },
  kind: {
    component: KindControl,
    accepts: (value) => isPlain(value) || (props.setting.option.type.endsWith('_array') && isListOf(isText)(value)),
  },
  form: { component: FormControl, accepts: (value) => isPlain(value) || isTable(value) },
  toml: { component: TomlControl, accepts: () => false },
}

/** A value the control can't show, such as "auto" for a number, appears as TOML instead. */
const control = computed(() => {
  const { component, accepts } = controls[props.setting.control]
  if (props.value === null || accepts(props.value)) return component
  return props.disabled ? RawControl : TomlControl
})
</script>

<template>
  <span
    v-if="value === null && disabled"
    role="group"
    :aria-label="setting.description.label"
    class="text-muted-foreground"
  >{{ t('setting.notSet') }}</span>
  <component
    :is="control"
    v-else
    :setting="setting"
    :value="value"
    :disabled="disabled"
    @change="(value: unknown) => emit('change', value)"
    @toml="(text: string) => emit('toml', text)"
  />
</template>
