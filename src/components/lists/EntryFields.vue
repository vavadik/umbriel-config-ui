<script setup lang="ts">
import type { ListEntry } from '@/bindings/ListEntry'
import SettingRow from '@/components/settings/SettingRow.vue'
import { kindOf, withFirstPass, withIdentity } from '@/lib/entries'
import { entryFields, type EntryList, type Setting } from '@/lib/sections'
import { useConfigStore } from '@/stores/config'
import { useWindowsStore } from '@/stores/windows'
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
const windows = useWindowsStore()

const kind = computed(() => kindOf(props.list.schemaPath))
const key = (setting: Setting) => setting.field.join('\n')
const settings = computed(() => {
  const { value, index, entry, draft } = props
  if (!config.state) return []
  const fields = entryFields(config.state, config.locale, props.list, { value, index, entry, draft })
  return withFirstPass(withIdentity(fields, t('list.identity')), t('names.firstPass'))
})
const required = computed(() => new Set(kind.value?.required.flat()))
const isRequired = (setting: Setting) =>
  setting.field.length === 1 && (setting.field[0]!.includes('|') || required.value.has(setting.field[0]!))

/** Chosen from the menu, but without a value yet. */
const added = ref<string[]>([])
const isShown = (setting: Setting) =>
  setting.value !== null || (isRequired(setting) && !props.entry) || added.value.includes(key(setting))

/** Rules say what they apply to, and what they do. */
const groups = computed(() => {
  const isWindow = props.list.schemaPath === 'window_rule'
  const parts = kind.value?.conditions
    ? [
        { title: t(isWindow ? 'rules.whenWindow' : 'rules.whenLayer'), add: t('rules.addCondition'), isMatch: true },
        { title: t('rules.then'), add: t('list.addSetting'), isMatch: false },
      ]
    : [{ title: null, add: t('list.addSetting'), isMatch: null }]
  return parts.map((part) => {
    const all = settings.value.filter(({ field }) => part.isMatch === null || (field[0] === 'match') === part.isMatch)
    return { ...part, shown: all.filter(isShown), others: all.filter((setting) => !isShown(setting)) }
  })
})

const count = computed(() => {
  if (props.list.schemaPath !== 'window_rule') return null
  const count = windows.count(Object(props.value).match)
  return count && t(count.exact ? 'rules.matches' : 'rules.atMost', count.windows)
})

const root = useTemplateRef<HTMLElement>('root')

async function add(setting: Setting) {
  added.value.push(key(setting))
  await nextTick()
  const rows = [...(root.value?.querySelectorAll<HTMLElement>('[data-field]') ?? [])]
  const row = rows.find((row) => row.dataset.field === key(setting))
  row?.querySelector<HTMLElement>('input, [role=switch], [role=combobox], [data-slot=button]')?.focus()
}

function remove(setting: Setting) {
  added.value = added.value.filter((other) => other !== key(setting))
}
</script>

<template>
  <div ref="root" class="flex flex-col gap-3">
    <div v-for="group in groups" :key="String(group.isMatch)" role="group" :aria-label="group.title ?? undefined">
      <div v-if="group.title" class="flex items-baseline gap-3">
        <p class="text-primary font-semibold">{{ group.title }}</p>
        <p v-if="group.isMatch && count" role="status" class="text-muted-foreground">{{ count }}</p>
      </div>
      <SettingRow
        v-for="setting in group.shown"
        :key="key(setting)"
        :data-field="key(setting)"
        :setting="setting"
        :removable="!disabled && !isRequired(setting)"
        @remove="remove(setting)"
      />
      <AddSetting
        v-if="!disabled && group.others.length"
        :settings="group.others"
        :label="group.add"
        class="mt-1"
        @pick="add"
      />
    </div>
  </div>
</template>
