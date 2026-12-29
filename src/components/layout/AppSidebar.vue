<script setup lang="ts">
import type { Section } from '@/lib/sections'
import { APP_SETTINGS, useUiStore } from '@/stores/ui'
import {
  AppWindow,
  Camera,
  CodeXml,
  Cog,
  CornerUpLeft,
  Files,
  Keyboard,
  Layers,
  LayoutDashboard,
  LayoutGrid,
  Monitor,
  Mouse,
  Palette,
  Puzzle,
  Settings,
  SlidersHorizontal,
  Sparkles,
  Spline,
  SquareStack,
  SquareTerminal,
} from '@lucide/vue'
import { computed, type Component } from 'vue'
import { useI18n } from 'vue-i18n'

const props = defineProps<{ sections: Section[] }>()
const { t } = useI18n()
const ui = useUiStore()

const icons: Record<string, Component> = {
  appearance: SlidersHorizontal,
  colors: Palette,
  animation: Spline,
  effects: Sparkles,
  layout: LayoutDashboard,
  workspaces: SquareStack,
  overview: LayoutGrid,
  displays: Monitor,
  input: Mouse,
  keybinds: Keyboard,
  window_rules: AppWindow,
  layer_rules: Layers,
  scratchpads: SquareTerminal,
  hot_corners: CornerUpLeft,
  capture: Camera,
  general: Settings,
  advanced: CodeXml,
  files: Files,
  [APP_SETTINGS]: Cog,
}

const items = computed(() => [
  ...props.sections.map(({ id, labelKey, label }) => ({ id, label: labelKey ? t(labelKey) : label })),
  { id: APP_SETTINGS, label: t('appSettings.title') },
])
</script>

<template>
  <nav
    :aria-label="t('app.sections')"
    class="flex gap-0.5 overflow-auto p-1 min-[760px]:w-52 min-[760px]:shrink-0 min-[760px]:flex-col min-[760px]:border-r min-[760px]:pr-3.5"
  >
    <button
      v-for="item in items"
      :key="item.id"
      type="button"
      :aria-current="item.id === ui.activeSection && !ui.query.trim() ? 'page' : undefined"
      :class="{ 'min-[760px]:mt-3': item.id === APP_SETTINGS }"
      class="hover:bg-muted focus-visible:ring-ring/50 aria-[current=page]:bg-primary aria-[current=page]:text-primary-foreground flex shrink-0 items-center gap-2.5 rounded-md px-2.5 py-1.5 text-left font-semibold whitespace-nowrap outline-none focus-visible:ring-3"
      @click="ui.openSection(item.id)"
    >
      <component :is="icons[item.id] ?? Puzzle" aria-hidden="true" class="size-4 shrink-0" />
      {{ item.label }}
    </button>
  </nav>
</template>
