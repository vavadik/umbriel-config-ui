<script setup lang="ts">
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Switch } from '@/components/ui/switch'
import { useConfigStore } from '@/stores/config'
import { useUiStore } from '@/stores/ui'
import { useEventListener } from '@vueuse/core'
import { computed, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
const config = useConfigStore()
const ui = useUiStore()

/** Without the files, the app can't tell what was changed. */
const canFilter = computed(() => !!config.state?.tree)

const search = useTemplateRef('search')
useEventListener(window, 'keydown', (event) => {
  if (event.ctrlKey && !event.shiftKey && !event.altKey && event.key === 'f') {
    event.preventDefault()
    search.value?.select()
    search.value?.focus()
  }
})
</script>

<template>
  <header class="flex flex-wrap items-center gap-x-3.5 gap-y-3">
    <h1 class="flex basis-full items-center gap-3 text-base font-bold">
      {{ t('app.title') }}
      <Badge variant="outline" class="text-muted-foreground">{{ t('app.readOnly') }}</Badge>
    </h1>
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
    <Button variant="outline" :disabled="config.reloading" @click="config.load()">{{ t('app.reload') }}</Button>
  </header>
</template>
