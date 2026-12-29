<script setup lang="ts">
import type { OpenWindow } from '@/bindings/OpenWindow'
import SearchMenu from '@/components/controls/SearchMenu.vue'
import { Button } from '@/components/ui/button'
import { exactPattern } from '@/lib/matching'
import { useWindowsStore } from '@/stores/windows'
import { AppWindow } from '@lucide/vue'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

defineProps<{ disabled?: boolean }>()
const emit = defineEmits<{ pick: [match: Record<string, string>] }>()
const { t } = useI18n()
const store = useWindowsStore()

const items = computed(() =>
  (store.windows ?? []).map((window) => ({
    id: window.id,
    label: window.app_id || window.title || t('rules.untitled'),
    help: window.app_id ? window.title : null,
    window,
  })),
)

/** The app ID stays the same as long as the window lives; a title often doesn't. */
function pick({ app_id, title }: OpenWindow) {
  emit('pick', app_id ? { app_id: exactPattern(app_id) } : { title: exactPattern(title ?? '') })
}
</script>

<template>
  <SearchMenu
    :items="items"
    :search-label="t('rules.searchWindows')"
    :empty="t('rules.noWindows')"
    @update:open="(open) => open && store.refresh()"
    @pick="(item) => pick(item.window)"
  >
    <Button size="sm" variant="outline" :disabled="disabled">
      <AppWindow aria-hidden="true" />{{ t('rules.fromWindow') }}
    </Button>
  </SearchMenu>
</template>
