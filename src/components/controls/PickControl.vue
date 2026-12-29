<script setup lang="ts" generic="Item extends { id: string; label: string; help?: string | null; group?: string | null }">
import { Button } from '@/components/ui/button'
import { ChevronDown } from '@lucide/vue'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import SearchMenu from './SearchMenu.vue'

/** Chooses one of many, or anything else that is typed. */
const props = defineProps<{ label: string; value: string; items: Item[]; disabled?: boolean }>()
const emit = defineEmits<{ pick: [id: string] }>()
const { t } = useI18n()

const text = computed(() => props.items.find((item) => item.id === props.value)?.label ?? props.value)
</script>

<template>
  <SearchMenu
    :items="items"
    :search-label="t('control.pick.search')"
    :empty="t('control.pick.empty')"
    :other="(text) => t('control.pick.other', { text })"
    @pick="(item) => emit('pick', item.id)"
    @other="(text) => emit('pick', text)"
  >
    <Button
      variant="outline"
      :disabled="disabled"
      :aria-label="label"
      class="min-w-36 justify-between font-normal disabled:opacity-100"
    >
      <span class="truncate">{{ text || t('control.pick.choose') }}</span>
      <ChevronDown aria-hidden="true" class="text-muted-foreground" />
    </Button>
  </SearchMenu>
</template>
