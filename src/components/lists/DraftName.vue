<script setup lang="ts">
import PickControl from '@/components/controls/PickControl.vue'
import { Input } from '@/components/ui/input'
import { valueIn } from '@/lib/json'
import { useConfigStore } from '@/stores/config'
import { computed, onMounted } from 'vue'

const props = defineProps<{ label: string; /** Offers the connected displays. */ isDisplay: boolean; disabled: boolean }>()
const text = defineModel<string>({ required: true })
const config = useConfigStore()

onMounted(() => props.isDisplay && config.readDisplays())

/** Connected displays without a section of their own. */
const displays = computed(() => {
  const taken = Object.keys(Object(valueIn(config.state?.values, ['output'])))
  return config.displays
    .filter(({ name, config_name }) => !taken.includes(name) && !(config_name && taken.includes(config_name)))
    .map(({ name, description }) => ({ id: name, label: name, help: description || null }))
})
</script>

<template>
  <PickControl v-if="isDisplay" :label="label" :value="text" :items="displays" :disabled="disabled" @pick="(name) => (text = name)" />
  <Input v-else v-model="text" :aria-label="label" :disabled="disabled" spellcheck="false" class="w-60" />
</template>
