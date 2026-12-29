<script setup lang="ts">
import FileLabel from '@/components/settings/FileLabel.vue'
import RuleSummary from '@/components/rules/RuleSummary.vue'
import { Badge } from '@/components/ui/badge'
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible'
import { blockedEntry } from '@/lib/editable'
import { LIST_KINDS } from '@/lib/entries'
import type { Card, EntryList } from '@/lib/sections'
import { useConfigStore } from '@/stores/config'
import { ChevronDown, GripVertical } from '@lucide/vue'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import EntryFields from './EntryFields.vue'
import EntryMenu, { type MenuItem } from './EntryMenu.vue'

const props = defineProps<{
  list: EntryList
  card: Card
  index: number
  menu: MenuItem[]
  /** Event handlers for the handle. Null when the entry can't move. */
  handle: Record<string, unknown> | null
  /** What happens if it is dropped now. */
  dropNote: string | null
}>()
const open = defineModel<boolean>('open', { required: true })
const { t } = useI18n()
const config = useConfigStore()

const blocked = computed(() => {
  const { entry } = props.card
  return entry && config.state ? blockedEntry(entry, config.state) : 'saving_off'
})
const reason = computed(() => {
  const file = props.card.entry?.file.split('/').at(-1)
  return blocked.value && blocked.value !== 'saving_off' && blocked.value !== 'mismatch'
    ? t(`setting.blocked.${blocked.value}`, { file })
    : null
})
</script>

<template>
  <Collapsible v-model:open="open" class="bg-card scroll-mt-4 rounded-lg border px-3.5">
    <div class="flex items-center gap-2">
      <button
        v-if="handle"
        type="button"
        tabindex="-1"
        :aria-label="t('list.drag', { title: card.title })"
        class="text-muted-foreground -ml-1.5 flex h-8 w-5 shrink-0 cursor-grab touch-none items-center"
        v-bind="handle"
      >
        <GripVertical aria-hidden="true" class="size-4" />
      </button>
      <CollapsibleTrigger class="min-w-0 flex-1 py-3 text-left text-base font-semibold wrap-anywhere">
        <RuleSummary
          v-if="LIST_KINDS[list.schemaPath]?.conditions"
          :list="list.schemaPath"
          :value="card.entry?.value"
          :settings="card.settings"
        />
        <template v-else>{{ card.title }}</template>
      </CollapsibleTrigger>
      <span v-if="dropNote" role="status" class="text-primary shrink-0">{{ dropNote }}</span>
      <Badge v-if="blocked === 'noctalia'" variant="outline">{{ t('list.byNoctalia') }}</Badge>
      <FileLabel v-if="card.entry" :file="card.entry.file" :line="card.entry.line" />
      <Badge v-else variant="secondary" class="text-muted-foreground">{{ t('list.builtin') }}</Badge>
      <EntryMenu v-if="menu.length" :label="t('list.menu', { title: card.title })" :items="menu" />
      <!-- The title does the same for the keyboard. -->
      <button type="button" tabindex="-1" aria-hidden="true" class="shrink-0 cursor-pointer py-3" @click="open = !open">
        <ChevronDown class="text-muted-foreground size-4 transition-transform" :class="{ 'rotate-180': open }" />
      </button>
    </div>
    <!-- As wide as the card, so hiding the overflow doesn't cut off focus rings. -->
    <CollapsibleContent
      class="motion-safe:data-[state=closed]:animate-collapsible-up motion-safe:data-[state=open]:animate-collapsible-down -mx-3.5 overflow-hidden"
    >
      <div class="px-3.5 pb-3">
        <p v-if="reason" class="text-muted-foreground pb-1">{{ reason }}</p>
        <EntryFields
          :list="list"
          :index="String(index)"
          :value="card.entry?.value ?? Object.fromEntries(card.settings.map((setting) => [setting.field[0], setting.value]))"
          :entry="card.entry"
          :disabled="!!blocked"
        />
      </div>
    </CollapsibleContent>
  </Collapsible>
</template>
