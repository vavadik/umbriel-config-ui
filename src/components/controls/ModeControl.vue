<script setup lang="ts">
import type { Setting } from '@/lib/sections'
import { useConfigStore } from '@/stores/config'
import { computed, onMounted } from 'vue'
import MenuControl from './MenuControl.vue'
import TextControl from './TextControl.vue'

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown] }>()
const config = useConfigStore()

// Nothing else needs them, so they are read only when a display is shown.
onMounted(() => config.readDisplays())

const modes = computed(() => config.displayNamed(props.setting.path[1]!)?.modes ?? [])
const menu = computed<Setting>(() => ({ ...props.setting, option: { ...props.setting.option, values: modes.value } }))
</script>

<template>
  <MenuControl
    v-if="modes.length"
    :setting="menu"
    :value="value"
    :disabled="disabled"
    @change="(value) => emit('change', value)"
  />
  <TextControl v-else :setting="setting" :value="value" :disabled="disabled" @change="(value) => emit('change', value)" />
</template>
