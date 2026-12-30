<script setup lang="ts">
import { Button } from '@/components/ui/button'
import { Switch } from '@/components/ui/switch'
import { useConfigStore } from '@/stores/config'
import { useUiStore } from '@/stores/ui'
import { Undo2 } from '@lucide/vue'
import { useEventListener } from '@vueuse/core'
import { computed, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
const config = useConfigStore()
const ui = useUiStore()

/** Without the files, the app can't tell what was changed. */
const canFilter = computed(() => !!config.state?.tree)

const search = useTemplateRef('search')
/** A dialog covers what these keys would change. */
const isCovered = () => !!document.querySelector('[role=dialog][data-state=open], [role=alertdialog][data-state=open]')

useEventListener(window, 'keydown', (event) => {
  if (isCovered()) return
  if (event.ctrlKey && !event.shiftKey && !event.altKey && event.key === 'f') {
    event.preventDefault()
    search.value?.select()
    search.value?.focus()
  }
  // A text field has its own undo.
  const isTyping = event.target instanceof Element && event.target.closest('input, textarea, [contenteditable]')
  if (event.ctrlKey && !event.shiftKey && !event.altKey && event.key === 'z' && !isTyping && config.state?.undo) {
    event.preventDefault()
    void config.undo()
  }
})
</script>

<template>
  <header class="flex flex-wrap items-center gap-x-3.5 gap-y-3">
    <h1 class="basis-full text-base font-bold">{{ t('app.title') }}</h1>
    <input
      ref="search"
      v-model="ui.query"
      type="search"
      :aria-label="t('app.search')"
      :placeholder="t('app.search')"
      class="bg-muted placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-ring/50 h-9 w-80 max-w-full rounded-md border px-3 outline-none focus-visible:ring-3"
    >
    <span class="flex-1" />
    <label class="flex items-center gap-2.5" :class="{ 'opacity-50': !canFilter }">
      {{ t('app.onlyChanged') }}
      <Switch v-model="ui.onlyChanged" :disabled="!canFilter" :aria-label="t('app.onlyChanged')" />
    </label>
    <Button data-undo variant="outline" :disabled="!config.state?.undo" @click="config.undo()">
      <Undo2 aria-hidden="true" />{{ t('app.undo') }}
    </Button>
    <Button variant="outline" :disabled="config.reloading" @click="config.load()">{{ t('app.reload') }}</Button>
  </header>
</template>
