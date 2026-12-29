<script setup lang="ts">
import { Input } from '@/components/ui/input'
import { useDraft } from '@/lib/draft'
import type { Setting } from '@/lib/sections'

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown] }>()

const { text, typed, discard } = useDraft(() => (props.value as string | null) ?? '')

function commit() {
  const value = typed()
  discard()
  if (value !== null) emit('change', value === '' && props.setting.option.default === null ? null : value)
}
</script>

<template>
  <Input
    v-model="text"
    :disabled="disabled"
    :aria-label="setting.description.label"
    :title="text || undefined"
    class="w-72 disabled:cursor-default disabled:opacity-100"
    @keydown.enter="commit"
    @keydown.esc="discard"
    @blur="commit"
  />
</template>
