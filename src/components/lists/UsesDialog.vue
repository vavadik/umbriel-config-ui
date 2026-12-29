<script setup lang="ts">
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog'
import { labelOfSection } from '@/lib/names'
import type { Use } from '@/lib/uses'
import { useConfigStore } from '@/stores/config'
import { ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
const config = useConfigStore()

/** Keeps its text while it closes. */
const shown = ref<{ name: string; places: string[] }>({ name: '', places: [] })
watch(
  () => config.uses,
  (uses) => uses && (shown.value = { name: uses.name, places: uses.uses.map(placeOf) }),
)

function placeOf({ section, card, setting }: Use): string {
  return [labelOfSection(section, t), card.title, setting.description.label].filter(Boolean).join(' › ')
}
</script>

<template>
  <AlertDialog :open="!!config.uses" @update:open="(open) => open || (config.uses = null)">
    <AlertDialogContent>
      <AlertDialogHeader>
        <AlertDialogTitle>{{ t('names.used', { name: shown.name }) }}</AlertDialogTitle>
        <AlertDialogDescription>{{ t('names.usedHelp') }}</AlertDialogDescription>
      </AlertDialogHeader>
      <ul class="max-h-60 list-disc overflow-y-auto pl-5">
        <li v-for="place in shown.places" :key="place">{{ place }}</li>
      </ul>
      <AlertDialogFooter>
        <AlertDialogCancel>{{ t('names.ok') }}</AlertDialogCancel>
      </AlertDialogFooter>
    </AlertDialogContent>
  </AlertDialog>
</template>
