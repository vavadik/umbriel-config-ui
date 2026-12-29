<script setup lang="ts">
import { curveNames, effectNames } from '@/lib/names'
import type { Setting } from '@/lib/sections'
import { useConfigStore } from '@/stores/config'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import PickControl from './PickControl.vue'

/** The name of a curve or an effect. */
const props = defineProps<{ setting: Setting; value: unknown; disabled: boolean }>()
const emit = defineEmits<{ change: [value: unknown] }>()
const { t } = useI18n()
const config = useConfigStore()

/** Rules and displays use the general effect unless they turn it off. */
const canTurnOff = computed(() => /^(window_rule|layer_rule|output\.)/.test(props.setting.schemaPath))

const items = computed(() => {
  const { option, schemaPath } = props.setting
  const values = config.state?.values
  const named = (names: string[], group?: string) => names.map((name) => ({ id: name, label: name, group }))
  const none = { id: '', label: t(option.default === null ? 'setting.notSet' : 'control.pick.none') }
  if (option.format === 'curve') {
    const { own, builtin } = curveNames(values)
    return [none, ...named(own, t('control.pick.own')), ...named(builtin, t('control.pick.builtin'))]
  }
  const off = { id: 'off', label: t('setting.off') }
  return [none, ...(canTurnOff.value ? [off] : []), ...named(effectNames(schemaPath, values))]
})

const text = computed(() => (props.value as string | null) ?? '')

function pick(name: string) {
  if (name !== text.value) emit('change', name || null)
}
</script>

<template>
  <PickControl :label="setting.description.label" :value="text" :items="items" :disabled="disabled" @pick="pick" />
</template>
