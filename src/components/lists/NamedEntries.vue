<script setup lang="ts">
import { Button } from '@/components/ui/button'
import { kindOf } from '@/lib/entries'
import type { NameList } from '@/lib/sections'
import { useConfigStore } from '@/stores/config'
import { useDraftsStore } from '@/stores/drafts'
import { Plus } from '@lucide/vue'
import { computed, nextTick, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import DraftCard from './DraftCard.vue'

/** Adds something with a name of its own, such as a curve or a display. */
const props = defineProps<{ names: NameList }>()
const { t } = useI18n()
const config = useConfigStore()
const drafts = useDraftsStore()

const title = computed(() => t(`list.names.${kindOf(props.names.schemaPath)?.name ?? 'other'}`))
const root = useTemplateRef<HTMLElement>('root')

async function start() {
  drafts.addNamed(props.names)
  await nextTick()
  const draft = [...(root.value?.querySelectorAll('[data-draft]') ?? [])].at(-1)
  draft?.scrollIntoView({ block: 'nearest' })
  draft?.querySelector<HTMLElement>('input, button')?.focus()
}
</script>

<template>
  <div ref="root" class="flex flex-col items-start gap-2.5">
    <DraftCard v-for="draft in drafts.namedOf(names)" :key="draft.id" :draft="draft" :name="title" class="self-stretch" />
    <Button v-if="config.state?.can_save" size="sm" variant="outline" @click="start">
      <Plus aria-hidden="true" />{{ t('list.add', { name: title }) }}
    </Button>
  </div>
</template>
