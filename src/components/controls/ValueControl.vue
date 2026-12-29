<script setup lang="ts">
import type { ControlKind, Setting } from '@/lib/sections'
import { computed, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import ColorControl from './ColorControl.vue'
import MenuControl from './MenuControl.vue'
import NumberControl from './NumberControl.vue'
import RawControl from './RawControl.vue'
import SwitchControl from './SwitchControl.vue'
import TextControl from './TextControl.vue'
import TomlControl from './TomlControl.vue'

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
/** `toml` is for values that only TOML can express. */
const emit = defineEmits<{ change: [value: unknown]; toml: [text: string] }>()
const { t } = useI18n()

const controls: Record<ControlKind, { component: Component; type: string }> = {
  switch: { component: SwitchControl, type: 'boolean' },
  number: { component: NumberControl, type: 'number' },
  menu: { component: MenuControl, type: 'string' },
  text: { component: TextControl, type: 'string' },
  color: { component: ColorControl, type: 'string' },
  toml: { component: TomlControl, type: '' },
}

/** A value the control can't show, such as "auto" for a number, appears as TOML instead. */
const control = computed(() => {
  const { component, type } = controls[props.setting.control]
  if (props.value === null || typeof props.value === type) return component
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
