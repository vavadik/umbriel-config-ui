<script setup lang="ts">
import { Button } from '@/components/ui/button'
import { ipc } from '@/lib/ipc'
import type { Setting } from '@/lib/sections'
import { useI18n } from 'vue-i18n'
import TextControl from './TextControl.vue'

const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown] }>()
const { t } = useI18n()

async function choose() {
  const current = props.value as string | null
  const file = await ipc.chooseFile(props.setting.description.label, current)
  if (file !== null && file !== current) emit('change', file)
}
</script>

<template>
  <div class="flex items-center gap-2">
    <TextControl :setting="setting" :value="value" :disabled="disabled" @change="(value) => emit('change', value)" />
    <Button v-if="!disabled" size="sm" variant="outline" @click="choose">{{ t('control.path.choose') }}</Button>
  </div>
</template>
