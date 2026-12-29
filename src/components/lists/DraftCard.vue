<script setup lang="ts">
import { Button } from '@/components/ui/button'
import { LIST_KINDS, missing } from '@/lib/entries'
import { describe } from '@/lib/descriptions'
import { useConfigStore } from '@/stores/config'
import { useDraftsStore, type Draft } from '@/stores/drafts'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import EntryFields from './EntryFields.vue'

const props = defineProps<{ draft: Draft; name: string }>()
const { t } = useI18n()
const config = useConfigStore()
const drafts = useDraftsStore()

const lacking = computed(() => {
  const kind = LIST_KINDS[props.draft.schemaPath]
  const fields = kind ? missing(kind, props.draft.value) : []
  return fields.map((field) => describe(`${props.draft.schemaPath}[].${field}`, config.locale).label)
})
</script>

<template>
  <div data-draft role="group" :aria-label="t('list.newTitle', { name })" class="bg-card border-primary rounded-lg border px-3.5 py-3">
    <p class="mb-1 text-base font-semibold">{{ t('list.newTitle', { name }) }}</p>
    <EntryFields :list="draft" index="new" :value="draft.value" :draft="draft.id" :disabled="draft.isSaving" />
    <div v-if="draft.failure" role="alert" class="border-destructive mt-2 rounded-md border px-2.5 py-1.5 wrap-anywhere">
      <p class="font-semibold">{{ t(`messages.${draft.failure.code}.title`) }}</p>
      <p>{{ t(`messages.${draft.failure.code}.body`, draft.failure.params) }}</p>
    </div>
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
