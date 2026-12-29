<script setup lang="ts">
import { parseChord } from '@/lib/chord'
import { computed } from 'vue'

/** A shortcut as keycaps. The submap isn't part of them. */
const props = defineProps<{ chord: string }>()

const keys = computed(() => {
  const chord = parseChord(props.chord)
  return chord ? [...chord.modifiers, chord.key] : [props.chord]
})
</script>

<template>
  <span class="inline-flex flex-wrap items-center gap-1">
    <kbd
      v-for="key in keys"
      :key="key"
      class="bg-secondary text-secondary-foreground rounded border border-b-2 px-1.5 py-0.5 font-mono text-xs"
    >{{ key }}</kbd>
  </span>
</template>
