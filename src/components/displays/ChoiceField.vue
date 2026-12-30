<script setup lang="ts">
import { Input } from '@/components/ui/input'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { computed, ref, useTemplateRef } from 'vue'

export interface Choice {
  value: string
  label: string
}

/** A menu that can also take something typed. */
const props = defineProps<{
  label: string
  value: string
  choices: Choice[]
  disabled: boolean
  custom?: {
    label: string
    /** What the field starts with. */
    text: string
    read: (text: string) => { value: string } | { error: string }
  }
}>()
const emit = defineEmits<{ change: [value: string] }>()

/** No real value can be this. */
const CUSTOM = '\0custom'

const text = ref<string | null>(null)
const error = ref<string | null>(null)
const input = useTemplateRef<{ $el: HTMLInputElement }>('input')
const shown = computed(() => props.choices.find(({ value }) => value === props.value)?.label ?? props.value)

function pick(value: string) {
  if (value !== CUSTOM) return emit('change', value)
  text.value = props.custom!.text
  // The menu gives the focus back to its button first.
  setTimeout(() => {
    input.value?.$el.focus()
    input.value?.$el.select()
  })
}

function commit() {
  if (text.value === null) return
  if (text.value === props.custom!.text) return stop()
  const result = props.custom!.read(text.value)
  if ('error' in result) {
    error.value = result.error
    return
  }
  stop()
  emit('change', result.value)
}

function stop() {
  text.value = error.value = null
}
</script>

<template>
  <div class="flex flex-col items-end gap-1">
    <Input
      v-if="text !== null"
      ref="input"
      v-model="text"
      :aria-label="label"
      :aria-invalid="!!error || undefined"
      class="w-44"
      @keydown.enter="commit"
      @keydown.esc="stop"
      @blur="commit"
    />
    <Select v-else :model-value="value" :disabled="disabled" @update:model-value="(value) => pick(value as string)">
      <SelectTrigger :aria-label="label" class="min-w-44 disabled:cursor-default disabled:opacity-100">
        <SelectValue>{{ shown }}</SelectValue>
      </SelectTrigger>
      <SelectContent>
        <SelectItem v-for="choice in choices" :key="choice.value" :value="choice.value">{{ choice.label }}</SelectItem>
        <SelectItem v-if="custom" :value="CUSTOM">{{ custom.label }}</SelectItem>
      </SelectContent>
    </Select>
    <p v-if="error" role="alert">{{ error }}</p>
  </div>
</template>
