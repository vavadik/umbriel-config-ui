<script setup lang="ts">
import type { Setting } from '@/lib/sections'
import ChordInput from './ChordInput.vue'

/** The keys for the shortcut of an app. Without keys, the shortcut is off. */
defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown] }>()
</script>

<template>
  <ChordInput
    :label="setting.description.label"
    :value="(value as string | null) ?? ''"
    :disabled="disabled"
    can-be-empty
    @change="(chord) => emit('change', chord)"
  />
</template>
