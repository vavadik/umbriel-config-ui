<script setup lang="ts">
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible'
import type { Card } from '@/lib/sections'
import { ChevronDown } from '@lucide/vue'
import FileLabel from './FileLabel.vue'
import SettingRow from './SettingRow.vue'

defineProps<{ card: Card }>()
</script>

<template>
  <!-- List entries start closed, because there can be dozens. -->
  <Collapsible :default-open="!card.entry" class="bg-card scroll-mt-4 rounded-lg border px-3.5">
    <CollapsibleTrigger v-if="card.title" class="group flex w-full items-center gap-3 py-3 text-left">
      <span class="min-w-0 flex-1 text-base font-semibold wrap-anywhere">{{ card.title }}</span>
      <FileLabel v-if="card.entry" :file="card.entry.file" :line="card.entry.line" />
      <ChevronDown
        aria-hidden="true"
        class="text-muted-foreground size-4 shrink-0 transition-transform group-data-[state=open]:rotate-180"
      />
    </CollapsibleTrigger>
    <CollapsibleContent class="pb-2" :class="{ 'pt-2': !card.title }">
      <SettingRow v-for="setting in card.settings" :key="setting.path.join('\n')" :setting="setting" />
    </CollapsibleContent>
  </Collapsible>
</template>
