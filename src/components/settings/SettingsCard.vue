<script setup lang="ts">
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible'
import type { Card } from '@/lib/sections'
import { ChevronDown } from '@lucide/vue'
import FileLabel from './FileLabel.vue'
import SettingRow from './SettingRow.vue'

defineProps<{ card: Card }>()
const open = defineModel<boolean>('open', { required: true })
</script>

<template>
  <Collapsible v-model:open="open" class="bg-card scroll-mt-4 rounded-lg border px-3.5">
    <CollapsibleTrigger v-if="card.title" class="group flex w-full items-center gap-3 py-3 text-left">
      <span class="min-w-0 flex-1 text-base font-semibold wrap-anywhere">{{ card.title }}</span>
      <FileLabel v-if="card.entry" :file="card.entry.file" :line="card.entry.line" />
      <ChevronDown
        aria-hidden="true"
        class="text-muted-foreground size-4 shrink-0 transition-transform group-data-[state=open]:rotate-180"
      />
    </CollapsibleTrigger>
    <!-- As wide as the card, so hiding the overflow doesn't cut off focus rings. -->
    <CollapsibleContent
      class="motion-safe:data-[state=closed]:animate-collapsible-up motion-safe:data-[state=open]:animate-collapsible-down -mx-3.5 overflow-hidden"
    >
      <!-- Padding of the animated element itself would never shrink away. -->
      <div class="px-3.5 pb-2" :class="{ 'pt-2': !card.title }">
        <SettingRow v-for="setting in card.settings" :key="setting.path.join('\n')" :setting="setting" />
      </div>
    </CollapsibleContent>
  </Collapsible>
</template>
