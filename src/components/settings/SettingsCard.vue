<script setup lang="ts">
import ListPage from '@/components/lists/ListPage.vue'
import NamedEntries from '@/components/lists/NamedEntries.vue'
import NamedLabel from '@/components/lists/NamedLabel.vue'
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible'
import { isNamed } from '@/lib/names'
import type { Card } from '@/lib/sections'
import { ChevronDown } from '@lucide/vue'
import SettingRow from './SettingRow.vue'

defineProps<{ card: Card }>()
const open = defineModel<boolean>('open', { required: true })
</script>

<template>
  <Collapsible v-model:open="open" class="bg-card scroll-mt-4 rounded-lg border px-3.5">
    <div v-if="card.title" class="flex items-center gap-2">
      <component
        :is="isNamed(card.schemaPath) ? NamedLabel : 'div'"
        v-bind="isNamed(card.schemaPath) ? { path: card.path, schemaPath: card.schemaPath } : {}"
        class="flex min-w-0 flex-1"
      >
        <CollapsibleTrigger class="min-w-0 flex-1 py-3 text-left text-base font-semibold wrap-anywhere">
          {{ card.title }}
        </CollapsibleTrigger>
      </component>
      <!-- The title does the same for the keyboard. -->
      <button type="button" tabindex="-1" aria-hidden="true" class="shrink-0 cursor-pointer py-3" @click="open = !open">
        <ChevronDown class="text-muted-foreground size-4 transition-transform" :class="{ 'rotate-180': open }" />
      </button>
    </div>
    <!-- As wide as the card, so hiding the overflow doesn't cut off focus rings. -->
    <CollapsibleContent
      class="motion-safe:data-[state=closed]:animate-collapsible-up motion-safe:data-[state=open]:animate-collapsible-down -mx-3.5 overflow-hidden"
    >
      <!-- Padding of the animated element itself would never shrink away. -->
      <div class="px-3.5 pb-2" :class="{ 'pt-2': !card.title }">
        <slot>
          <SettingRow v-for="setting in card.settings" :key="setting.path.join('\n')" :setting="setting" />
        </slot>
        <NamedEntries v-for="names in card.names" :key="names.schemaPath" :names="names" class="py-1" />
        <ListPage v-for="list in card.lists" :key="list.list.join('.')" :list="list" :title="list.title" class="mt-2" />
      </div>
    </CollapsibleContent>
  </Collapsible>
</template>
