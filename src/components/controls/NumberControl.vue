<script setup lang="ts">
import { Input } from '@/components/ui/input'
import { Slider } from '@/components/ui/slider'
import { useDraft } from '@/lib/draft'
import type { Setting } from '@/lib/sections'
import { useTimeoutFn } from '@vueuse/core'
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

/** Beyond this, a slider is too coarse to be useful. */
const WIDEST_SLIDER = 1000
/** How long to wait for another arrow key before saving. */
const KEY_PAUSE = 400

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown] }>()
const { t } = useI18n()

const isWhole = computed(() => props.setting.option.type === 'int')
const step = computed(() => (isWhole.value ? 1 : 0.01))
// Umbriel stores fractions in 32 bits, so 0.9 arrives as 0.8999999761581421.
const value = computed(() => {
  const number = props.value as number | null
  return number === null || Number.isInteger(number) ? number : Number(number.toPrecision(6))
})
const range = computed(() => {
  const { min, max } = props.setting.option
  return min !== null && max !== null && max - min <= WIDEST_SLIDER ? { min, max } : null
})

/** Where the slider is while it moves. */
const moving = ref<number | null>(null)
const shown = computed(() => moving.value ?? value.value)
const { text, typed, discard } = useDraft(() => shown.value?.toString() ?? '')
const error = ref<string | null>(null)

let isDragging = false
const { start: saveSoon, stop: dontSave, isPending } = useTimeoutFn(saveSlider, KEY_PAUSE, { immediate: false })
watch(value, () => {
  if (!isPending.value) moving.value = null
})
onBeforeUnmount(() => {
  if (isPending.value) saveSlider()
})

function move(position: number | undefined) {
  moving.value = position ?? null
  cancelTyping()
}

function release(position: number | undefined) {
  moving.value = position ?? null
  if (isDragging) saveSlider()
  else saveSoon()
  isDragging = false
}

function saveSlider() {
  dontSave()
  const number = moving.value
  moving.value = null
  if (number !== null && number !== value.value) emit('change', number)
}

function commit() {
  const input = typed()
  if (input === null) return cancelTyping()
  const { option } = props.setting
  if (input.trim() === '' && option.default === null) {
    cancelTyping()
    return emit('change', null)
  }
  const number = input.trim() === '' ? NaN : Number(input.replace(',', '.'))
  error.value = problem(number)
  if (error.value) return
  dontSave()
  moving.value = null
  cancelTyping()
  if (number !== value.value) emit('change', number)
}

function problem(number: number): string | null {
  const { min, max } = props.setting.option
  if (!Number.isFinite(number)) return t(isWhole.value ? 'setting.invalid.whole' : 'setting.invalid.number')
  if (isWhole.value && !Number.isInteger(number)) return t('setting.invalid.whole')
  if ((min === null || number >= min) && (max === null || number <= max)) return null
  if (min !== null && max !== null) return t('setting.invalid.range', { min, max })
  return min !== null ? t('setting.invalid.min', { min }) : t('setting.invalid.max', { max })
}

function cancelTyping() {
  discard()
  error.value = null
}
</script>

<template>
  <div class="flex flex-col items-end gap-1">
    <div class="flex items-center gap-2.5">
      <Slider
        v-if="range && shown !== null"
        :model-value="[shown]"
        :min="range.min"
        :max="range.max"
        :step="step"
        :disabled="disabled"
        :aria-label="setting.description.label"
        class="w-44 data-disabled:opacity-100"
        @pointerdown="isDragging = true"
        @keydown="isDragging = false"
        @update:model-value="(positions) => move(positions?.[0])"
        @value-commit="(positions) => release(positions[0])"
      />
      <Input
        v-model="text"
        :disabled="disabled"
        :aria-label="setting.description.label"
        :aria-invalid="!!error || undefined"
        inputmode="decimal"
        class="w-18 disabled:cursor-default disabled:opacity-100"
        @keydown.enter="commit"
        @keydown.esc="cancelTyping"
        @blur="commit"
      />
      <span class="text-muted-foreground w-5">{{ setting.description.unit }}</span>
    </div>
    <p v-if="error" role="alert">{{ error }}</p>
  </div>
</template>
