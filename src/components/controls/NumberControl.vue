<script setup lang="ts">
import { Input } from '@/components/ui/input'
import { Slider } from '@/components/ui/slider'
import { useDraft } from '@/lib/draft'
import type { Setting } from '@/lib/sections'
import { useSliding } from '@/lib/sliding'
import { withoutNoise } from '@/lib/toml'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

/** Beyond this, a slider is too coarse to be useful. */
const WIDEST_SLIDER = 1000

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown] }>()
const { t } = useI18n()

const isWhole = computed(() => props.setting.option.type === 'int')
const step = computed(() => (isWhole.value ? 1 : 0.01))
const value = computed(() => (props.value === null ? null : withoutNoise(props.value as number)))
const range = computed(() => {
  const { min, max } = props.setting.option
  return min !== null && max !== null && max - min <= WIDEST_SLIDER ? { min, max } : null
})

const { moving, move, release, startDragging, startKeys, cancel, follow } = useSliding(change)
const shown = computed(() => moving.value ?? value.value)
const { text, typed, discard } = useDraft(() => shown.value?.toString() ?? '')
const error = ref<string | null>(null)
watch(value, follow)

function slide(positions: number[] | undefined) {
  if (!positions) return
  move(positions[0]!)
  cancelTyping()
}

function change(number: number) {
  if (number !== value.value) emit('change', number)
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
  cancel()
  cancelTyping()
  change(number)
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
        @pointerdown="startDragging"
        @keydown="startKeys"
        @update:model-value="slide"
        @value-commit="release"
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
