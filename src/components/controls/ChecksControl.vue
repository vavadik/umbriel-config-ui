<script setup lang="ts">
import type { Setting } from '@/lib/sections'
import { computed } from 'vue'

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown] }>()

const chosen = computed(() => {
  const { value } = props
  return (value === null || value === undefined ? [] : Array.isArray(value) ? value : [value]) as string[]
})
/** Includes values the schema doesn't list, so they never disappear. */
const choices = computed(() => [...new Set([...(props.setting.option.values ?? []), ...chosen.value])])

function toggle(choice: string, on: boolean) {
  emit('change', on ? [...chosen.value, choice] : chosen.value.filter((other) => other !== choice))
}
</script>

<template>
  <div role="group" :aria-label="setting.description.label" class="flex max-w-96 flex-wrap justify-end gap-x-4 gap-y-1.5">
    <label
      v-for="choice in choices"
      :key="choice"
      class="flex items-center gap-1.5"
      :class="{ 'cursor-pointer': !disabled }"
    >
      <input
        type="checkbox"
        :checked="chosen.includes(choice)"
        :disabled="disabled"
        :aria-label="choice"
        class="accent-primary size-4"
        :class="{ 'cursor-pointer': !disabled }"
        @change="toggle(choice, ($event.target as HTMLInputElement).checked)"
      >
      {{ choice }}
    </label>
  </div>
</template>
