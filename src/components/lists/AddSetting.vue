<script setup lang="ts">
import SearchMenu from '@/components/controls/SearchMenu.vue'
import { Button } from '@/components/ui/button'
import type { Setting } from '@/lib/sections'
import { Plus } from '@lucide/vue'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

const props = defineProps<{ settings: Setting[]; label: string }>()
const emit = defineEmits<{ pick: [setting: Setting] }>()
const { t } = useI18n()

const items = computed(() =>
  props.settings.map((setting) => ({
    id: setting.field.join('.'),
    label: setting.description.label,
    help: setting.description.description,
    setting,
  })),
)
</script>

<template>
  <SearchMenu
    :items="items"
    :search-label="t('list.searchSettings')"
    :empty="t('list.noSettings')"
    @pick="(item) => emit('pick', item.setting)"
  >
    <Button size="sm" variant="outline"><Plus aria-hidden="true" />{{ label }}</Button>
  </SearchMenu>
</template>
