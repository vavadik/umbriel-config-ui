<script setup lang="ts">
import { Input } from '@/components/ui/input'
import { Slider } from '@/components/ui/slider'
import type { Setting } from '@/lib/sections'
import { computed } from 'vue'

/** Beyond this, a slider is too coarse to be useful. */
const WIDEST_SLIDER = 1000

const props = defineProps<{ setting: Setting; disabled: boolean }>()

// Umbriel stores fractions in 32 bits, so 0.9 arrives as 0.8999999761581421.
const value = computed(() => {
  const number = props.setting.value as number
  return Number.isInteger(number) ? number : Number(number.toPrecision(6))
})
const range = computed(() => {
  const { min, max } = props.setting.option
  return min !== null && max !== null && max - min <= WIDEST_SLIDER ? { min, max } : null
})
const step = computed(() => (props.setting.option.type === 'int' ? 1 : 0.01))
</script>

<template>
  <div class="flex items-center gap-2.5">
    <Slider
      v-if="range"
      :model-value="[value]"
      :min="range.min"
      :max="range.max"
      :step="step"
      :disabled="disabled"
      :aria-label="setting.description.label"
      class="w-44 data-disabled:opacity-100"
    />
    <Input
      :model-value="value"
      :disabled="disabled"
      :aria-label="setting.description.label"
      inputmode="decimal"
      class="w-18 disabled:cursor-default disabled:opacity-100"
    />
    <span class="text-muted-foreground w-5">{{ setting.description.unit }}</span>
  </div>
</template>
