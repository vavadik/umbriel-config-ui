<script setup lang="ts" generic="Item extends { id: string; label: string; help?: string | null; group?: string | null }">
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { ListboxContent, ListboxFilter, ListboxGroup, ListboxGroupLabel, ListboxItem, ListboxRoot } from 'reka-ui'
import { computed, ref, watch } from 'vue'

const props = defineProps<{ items: Item[]; searchLabel: string; empty: string; /** Names the choice of the typed text itself. */ other?: (text: string) => string }>()
const emit = defineEmits<{ pick: [item: Item]; other: [text: string] }>()
const open = defineModel<boolean>('open', { default: false })

const query = ref('')
watch(open, () => (query.value = ''))

const found = computed(() => {
  const words = query.value.toLowerCase().split(/\s+/).filter(Boolean)
  return props.items.filter(({ label, help, id }) => {
    const text = `${label}\n${help ?? ''}\n${id}`.toLowerCase()
    return words.every((word) => text.includes(word))
  })
})
/** In the order in which the groups first appear. */
const groups = computed(() => {
  const groups = new Map<string, Item[]>()
  for (const item of found.value) {
    const name = item.group ?? ''
    groups.set(name, [...(groups.get(name) ?? []), item])
  }
  return [...groups].map(([name, items]) => ({ name, items }))
})

const typed = computed(() => {
  const text = query.value.trim()
  return props.other && text && !props.items.some((item) => item.id === text) ? text : null
})

function pickTyped() {
  open.value = false
  emit('other', typed.value!)
}

function pick(item: Item) {
  open.value = false
  emit('pick', item)
}
</script>

<template>
  <Popover v-model:open="open">
    <PopoverTrigger as-child><slot /></PopoverTrigger>
    <PopoverContent align="start" class="w-96 gap-1.5 p-1.5">
      <ListboxRoot highlight-on-hover>
        <ListboxFilter
          v-model="query"
          auto-focus
          :aria-label="searchLabel"
          :placeholder="searchLabel"
          class="border-input placeholder:text-muted-foreground mb-1.5 h-8 w-full rounded-md border bg-transparent px-2.5 outline-none"
        />
        <ListboxContent class="max-h-80 overflow-y-auto">
          <ListboxGroup v-for="group in groups" :key="group.name">
            <ListboxGroupLabel v-if="group.name" class="text-muted-foreground px-2 pt-2 pb-1 text-xs font-semibold">
              {{ group.name }}
            </ListboxGroupLabel>
            <ListboxItem
              v-for="item in group.items"
              :key="item.id"
              :value="item.id"
              class="data-highlighted:bg-accent data-highlighted:text-accent-foreground cursor-pointer rounded-md px-2 py-1.5 outline-none"
              @select="pick(item)"
            >
              <div class="font-medium wrap-anywhere">{{ item.label }}</div>
              <div v-if="item.help" class="text-muted-foreground text-xs">{{ item.help }}</div>
            </ListboxItem>
          </ListboxGroup>
          <ListboxItem
            v-if="typed"
            :value="`\n${typed}`"
            class="data-highlighted:bg-accent data-highlighted:text-accent-foreground cursor-pointer rounded-md px-2 py-1.5 outline-none"
            @select="pickTyped"
          >
            {{ other!(typed) }}
          </ListboxItem>
          <p v-else-if="!found.length" class="text-muted-foreground px-2 py-1.5">{{ empty }}</p>
        </ListboxContent>
      </ListboxRoot>
    </PopoverContent>
  </Popover>
</template>
