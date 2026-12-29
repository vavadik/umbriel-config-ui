<script setup lang="ts">
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import { actionOf } from '@/lib/keybinds'
import { useActionsStore } from '@/stores/actions'
import { computed } from 'vue'

/** What a keybind does. For a command, the command says it best. */
const props = defineProps<{ value: JsonValue }>()
const actions = useActionsStore()

const action = computed(() => actionOf(props.value))
const isCommand = computed(() => action.value.name.startsWith('spawn') && !!action.value.rest)
const help = computed(() => (isCommand.value ? null : actions.find(action.value.name)?.description))
const code = computed(() => (isCommand.value || help.value ? action.value.rest : `${action.value.name} ${action.value.rest}`))
</script>

<template>
  <span class="wrap-anywhere">
    <span v-if="help">{{ help }}</span>
    <code v-if="code.trim()" class="text-xs" :class="{ 'text-muted-foreground ml-2': help }">{{ code }}</code>
  </span>
</template>
