<script setup lang="ts">
import type { ListEntry } from '@/bindings/ListEntry'
import SettingRow from '@/components/settings/SettingRow.vue'
import { LIST_KINDS, withIdentity } from '@/lib/entries'
import { entryFields, type EntryList, type Setting } from '@/lib/sections'
import { useConfigStore } from '@/stores/config'
import { computed, nextTick, ref, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import AddSetting from './AddSetting.vue'

const props = defineProps<{
  list: Pick<EntryList, 'list' | 'schemaPath'>
  /** Its place among all entries of the list. */
  index: string
  value: unknown
  entry?: ListEntry | null
  draft?: number
  disabled?: boolean
}>()
const { t } = useI18n()
const config = useConfigStore()

const key = (setting: Setting) => setting.field.join('\n')
const settings = computed(() => {
  const { value, index, entry, draft } = props
  if (!config.state) return []
  const fields = entryFields(config.state, config.locale, props.list, { value, index, entry, draft })
  return withIdentity(fields, t('list.identity'))
})
const required = computed(() => new Set(LIST_KINDS[props.list.schemaPath]?.required.flat()))
const isRequired = (setting: Setting) => setting.field.length === 1 && (setting.field[0]!.includes('|') || required.value.has(setting.field[0]!))

/** Chosen from the menu, but without a value yet. */
const added = ref<string[]>([])
const shown = computed(() =>
  settings.value.filter(
    (setting) => setting.value !== null || (isRequired(setting) && !props.entry) || added.value.includes(key(setting)),
  ),
)
const others = computed(() => settings.value.filter((setting) => !shown.value.includes(setting)))

const rows = useTemplateRef<HTMLElement>('rows')

async function add(setting: Setting) {
  added.value.push(key(setting))
  await nextTick()
  const row = rows.value?.children[shown.value.findIndex((other) => key(other) === key(setting))]
  row?.querySelector<HTMLElement>('input, button[role], [data-slot=button]')?.focus()
}

function remove(setting: Setting) {
  added.value = added.value.filter((other) => other !== key(setting))
}
</script>

<template>
  <div ref="rows">
    <SettingRow
      v-for="setting in shown"
      :key="key(setting)"
      :setting="setting"
      :removable="!disabled && !isRequired(setting)"
      @remove="remove(setting)"
    />
  </div>
  <AddSetting v-if="!disabled && others.length" :settings="others" class="mt-1" @pick="add" />
</template>
