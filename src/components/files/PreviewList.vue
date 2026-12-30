<script setup lang="ts">
import type { Difference } from '@/bindings/Difference'
import type { Preview } from '@/bindings/Preview'
import type { Diagnostic } from '@/bindings/Diagnostic'
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import RuleSummary from '@/components/rules/RuleSummary.vue'
import { LIST_KINDS } from '@/lib/entries'
import { entryFields } from '@/lib/sections'
import { formatToml } from '@/lib/toml'
import { useConfigStore } from '@/stores/config'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import FoldSection from './FoldSection.vue'
import SecretText from './SecretText.vue'

/** Groups with more rows than this start closed. */
const MOST = 20
const ARROW = '→'

const props = defineProps<{ preview: Preview }>()
const { t } = useI18n()
const config = useConfigStore()

interface Row {
  key: string
  label: string
  value?: Difference
  /** An entry of a list. */
  entry?: { list: string; value: JsonValue; isNew: boolean }
}

const groups = computed(() => {
  const found = new Map<string, { title: string; rows: Row[] }>()
  const add = (path: string[], row: (label: string) => Row) => {
    const { section, sectionLabel, label } = config.placeOf(path)
    if (!found.has(section)) found.set(section, { title: sectionLabel, rows: [] })
    found.get(section)!.rows.push(row(label))
  }
  for (const value of props.preview.values) add(value.path, (label) => ({ key: value.path.join('\n'), label, value }))
  for (const { list, added, removed, reordered } of props.preview.lists) {
    const key = list.join('.')
    const entries = (values: JsonValue[], isNew: boolean) =>
      values.forEach((value, index) =>
        add(list, (label) => ({ key: `${key} ${isNew} ${index}`, label, entry: { list: key, value, isNew } })),
      )
    entries(removed, false)
    entries(added, true)
    if (reordered) add(list, (label) => ({ key: `${key} order`, label: t('transfer.reordered', { label }) }))
  }
  const order = config.sections.map(({ id }) => id)
  const rank = (id: string) => (order.includes(id) ? order.indexOf(id) : order.length)
  return [...found].sort(([a], [b]) => rank(a) - rank(b)).map(([id, group]) => ({ id, ...group }))
})

const isRule = (list: string) => !!LIST_KINDS[list]?.conditions
const fieldsOf = (list: string, value: JsonValue) =>
  entryFields(config.state!, config.locale, { list: [list], schemaPath: list }, { value, index: '0' })

/** Some of them decide which code programs load. */
const variables = computed(() => props.preview.values.filter((value) => isSecret(value) && value.after !== null))

const isSecret = ({ path }: Difference) => path[0] === 'environment'
const textOf = (value: JsonValue | null) => (typeof value === 'string' ? value : formatToml(value))
const changeText = ({ before, after }: Difference) =>
  [before === null ? t('transfer.notSet') : textOf(before), after === null ? t('transfer.notSet') : textOf(after)].join(` ${ARROW} `)

const placeOf = ({ file, line }: Diagnostic) => [file, line].filter((part) => part !== null).join(':')
</script>

<template>
  <section v-if="preview.commands.length" class="border-warning rounded-md border px-2.5 py-2">
    <h3 class="mb-1 font-semibold">{{ t('transfer.newCommands') }}</h3>
    <ul class="flex flex-col gap-1">
      <li v-for="(command, index) in preview.commands" :key="index" class="wrap-anywhere">
        {{ config.placeOf(command.path).label }}
        <code class="ml-1 text-xs whitespace-pre-wrap">{{ command.text }}</code>
      </li>
    </ul>
  </section>

  <section v-if="variables.length" data-variables class="border-warning rounded-md border px-2.5 py-2">
    <h3 class="mb-1 font-semibold">{{ t('transfer.newVariables') }}</h3>
    <ul class="flex flex-col gap-1">
      <li v-for="variable in variables" :key="variable.path.join('.')" class="flex flex-wrap items-center gap-x-3 wrap-anywhere">
        <span>{{ variable.path.at(-1) }}</span>
        <SecretText :name="variable.path.at(-1)!" :text="textOf(variable.after)" class="ml-auto" />
      </li>
    </ul>
  </section>

  <FoldSection v-for="group in groups" :key="group.id" :title="group.title" :count="group.rows.length" :open="group.rows.length <= MOST">
    <li v-for="row in group.rows" :key="row.key" class="flex flex-wrap items-baseline gap-x-3 wrap-anywhere">
      <template v-if="row.entry">
        <span class="text-muted-foreground">{{ t(row.entry.isNew ? 'transfer.added' : 'transfer.removed') }}</span>
        <span v-if="isRule(row.entry.list)" class="min-w-0 flex-1">
          <RuleSummary :list="row.entry.list" :value="row.entry.value" :settings="fieldsOf(row.entry.list, row.entry.value)" />
        </span>
        <span v-else class="min-w-0 flex-1">{{ row.label }} <code class="text-xs">{{ textOf(row.entry.value) }}</code></span>
      </template>
      <template v-else>
        <span>{{ row.label }}</span>
        <SecretText v-if="row.value && isSecret(row.value)" :name="row.value.path.at(-1)!" :text="changeText(row.value)" class="ml-auto" />
        <span v-else-if="row.value" class="ml-auto text-right">
          <code class="text-muted-foreground text-xs">{{ row.value.before === null ? t('transfer.notSet') : textOf(row.value.before) }}</code>
          <span class="text-muted-foreground px-1.5">{{ ARROW }}</span>
          <code class="text-xs">{{ row.value.after === null ? t('transfer.notSet') : textOf(row.value.after) }}</code>
        </span>
      </template>
    </li>
  </FoldSection>

  <FoldSection v-if="preview.warnings.length" :title="t('transfer.warnings')" :count="preview.warnings.length" :open="false">
    <li v-for="(warning, index) in preview.warnings" :key="index" class="wrap-anywhere">
      {{ warning.message }} <code class="text-muted-foreground text-xs">{{ placeOf(warning) }}</code>
    </li>
  </FoldSection>
  <FoldSection v-if="preview.skipped.length" :title="t('transfer.skipped')" :count="preview.skipped.length" :open="false">
    <li v-for="(skipped, index) in preview.skipped" :key="index" class="wrap-anywhere">
      <template v-if="skipped.path.length">{{ `${config.placeOf(skipped.path).label}: ` }}</template>
      <span class="text-muted-foreground">{{ t(`messages.${skipped.reason.code}.body`, skipped.reason.params) }}</span>
    </li>
  </FoldSection>
  <FoldSection v-if="preview.files.length" :title="t('transfer.files')" :count="preview.files.length" :open="false">
    <li v-for="file in preview.files" :key="file.path" class="flex flex-wrap gap-x-3">
      <code class="mr-auto text-xs wrap-anywhere">{{ file.path }}</code>
      <span class="text-muted-foreground">{{ t(`transfer.fileKind.${file.kind}`) }}</span>
    </li>
  </FoldSection>
</template>
