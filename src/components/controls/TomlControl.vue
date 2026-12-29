<script setup lang="ts">
import { Input } from '@/components/ui/input'
import { useDraft } from '@/lib/draft'
import type { Setting } from '@/lib/sections'
import { formatToml } from '@/lib/toml'
import { useConfigStore } from '@/stores/config'
import { watch } from 'vue'

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown]; toml: [text: string] }>()
const config = useConfigStore()

const { text, typed, discard } = useDraft(() => formatToml(props.value))
let sent: string | null = null

function commit(isRepeated: boolean) {
  const value = typed()?.trim()
  if (value === undefined) return discard()
  if (value === '') {
    discard()
    return emit('change', null)
  }
  if (value === sent && !isRepeated) return
  sent = value
  emit('toml', value)
}

// The typed text stays until it is saved, so a mistake in a long list can be corrected.
watch(
  () => props.setting,
  () => {
    if (sent === null || config.errorOf(props.setting)) return
    if (typed()?.trim() === sent) discard()
    sent = null
  },
)
</script>

<template>
  <Input
    v-model="text"
    :disabled="disabled"
    :aria-label="setting.description.label"
    :title="text || undefined"
    spellcheck="false"
    class="w-72 font-mono disabled:cursor-default disabled:opacity-100"
    @keydown.enter="commit(true)"
    @keydown.esc="discard"
    @blur="commit(false)"
  />
</template>
