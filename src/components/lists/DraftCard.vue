<script setup lang="ts">
import type { JsonValue } from '@/bindings/serde_json/JsonValue'
import ValueControl from '@/components/controls/ValueControl.vue'
import MessageBox from '@/components/settings/MessageBox.vue'
import { Button } from '@/components/ui/button'
import { describe } from '@/lib/descriptions'
import { kindOf, missing } from '@/lib/entries'
import { ENTRY, NAME } from '@/lib/schema-path'
import { entryFields } from '@/lib/sections'
import { useConfigStore } from '@/stores/config'
import { useDraftsStore, type Draft } from '@/stores/drafts'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import DraftName from './DraftName.vue'
import EntryFields from './EntryFields.vue'

const props = defineProps<{ draft: Draft; name: string }>()
const { t } = useI18n()
const config = useConfigStore()
const drafts = useDraftsStore()

const kind = computed(() => kindOf(props.draft.schemaPath))
const nameLabels = computed(() => (props.draft.names ?? []).map((_, index) => t(`names.fields.${kind.value?.names?.[index] ?? 'name'}`)))

/** Something that is only a value, such as a variable, fits on the line of its name. */
const single = computed(() => {
  const { draft } = props
  if (!config.state || !kind.value?.value) return null
  const [setting] = entryFields(config.state, config.locale, draft, { value: draft.value, index: 'new', draft: draft.id })
  return setting && { ...setting, description: { ...setting.description, label: t(`names.fields.${kind.value.value}`) } }
})

const lacking = computed(() => {
  const { names, schemaPath, value } = props.draft
  const lackingNames = nameLabels.value.filter((_, index) => !names![index]!.trim())
  const start = schemaPath.endsWith(NAME) ? schemaPath : schemaPath + ENTRY
  const fields = kind.value ? missing(kind.value, value) : []
  return [
    ...lackingNames,
    ...fields.map((field) => single.value?.description.label ?? describe(`${start}.${field}`, config.locale).label),
  ]
})

function change(value: unknown) {
  drafts.change(single.value!, value === null ? { kind: 'reset' } : { kind: 'set', value: value as JsonValue })
}
</script>

<template>
  <div data-draft role="group" :aria-label="t('list.newTitle', { name })" class="bg-card border-primary rounded-lg border px-3.5 py-3">
    <p class="mb-1 text-base font-semibold">{{ t('list.newTitle', { name }) }}</p>
    <div v-if="draft.names" data-line class="flex flex-wrap gap-x-4 gap-y-2 py-2">
      <div v-for="(label, index) in nameLabels" :key="label" class="flex flex-col gap-1">
        <span aria-hidden="true" class="font-semibold">{{ label }}</span>
        <DraftName
          :label="label"
          :is-display="draft.schemaPath === `output.${NAME}`"
          :disabled="draft.isSaving"
          :model-value="draft.names[index]!"
          @update:model-value="(text) => drafts.setName(draft.id, index, text)"
        />
      </div>
      <div v-if="single" class="flex flex-col gap-1">
        <span aria-hidden="true" class="font-semibold">{{ single.description.label }}</span>
        <ValueControl
          :setting="single"
          :value="single.value"
          :disabled="draft.isSaving"
          @change="change"
          @toml="(text) => drafts.change(single!, { kind: 'set_toml', value: text })"
        />
      </div>
    </div>
    <p v-if="kind?.help" class="text-muted-foreground">{{ t(`names.help.${kind.help}`) }}</p>
    <EntryFields v-if="!single && !kind?.isEmpty" :list="draft" index="new" :value="draft.value" :draft="draft.id" :disabled="draft.isSaving" />
    <MessageBox v-if="draft.failure" :message="draft.failure" class="mt-2" />
    <div data-draft-actions class="mt-3 flex items-center justify-end gap-2">
      <span v-if="lacking.length" class="text-muted-foreground mr-auto">
        {{ t('list.missing', { fields: lacking.join(', ') }) }}
      </span>
      <Button size="sm" variant="outline" :disabled="draft.isSaving" @click="drafts.cancel(draft.id)">
        {{ t('list.cancel') }}
      </Button>
      <Button size="sm" :disabled="lacking.length > 0 || draft.isSaving" @click="drafts.save(draft.id)">
        {{ t('list.save') }}
      </Button>
    </div>
  </div>
</template>
