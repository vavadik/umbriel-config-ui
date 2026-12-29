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

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown] }>()
const { t } = useI18n()

const controls: Record<ControlKind, { component: Component; type: string }> = {
  switch: { component: SwitchControl, type: 'boolean' },
  number: { component: NumberControl, type: 'number' },
  menu: { component: MenuControl, type: 'string' },
  text: { component: TextControl, type: 'string' },
  color: { component: ColorControl, type: 'string' },
  raw: { component: RawControl, type: '' },
}

/** A value the control can't show, such as "auto" for a number, appears as text instead. */
const control = computed(() => {
  const { component, type } = controls[props.setting.control]
  return props.value === null || typeof props.value === type ? component : RawControl
})
</script>

<template>
  <span
    v-if="value === null && (disabled || control === RawControl)"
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
  />
</template>
