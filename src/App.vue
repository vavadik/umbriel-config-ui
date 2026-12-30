<script setup lang="ts">
import AppHeader from '@/components/layout/AppHeader.vue'
import AppSidebar from '@/components/layout/AppSidebar.vue'
import CloseDialog from '@/components/layout/CloseDialog.vue'
import DiagnosticsBanner from '@/components/layout/DiagnosticsBanner.vue'
import SaveNotice from '@/components/layout/SaveNotice.vue'
import StatusScreen from '@/components/layout/StatusScreen.vue'
import TrialDialog from '@/components/layout/TrialDialog.vue'
import UsesDialog from '@/components/lists/UsesDialog.vue'
import EveryWindowDialog from '@/components/rules/EveryWindowDialog.vue'
import AppSettingsPage from '@/components/settings/AppSettingsPage.vue'
import SearchResults from '@/components/settings/SearchResults.vue'
import SectionPage from '@/components/settings/SectionPage.vue'
import { ipc } from '@/lib/ipc'
import { onlyChanged } from '@/lib/sections'
import { useConfigStore } from '@/stores/config'
import { APP_SETTINGS, useUiStore } from '@/stores/ui'
import { useDisplaysStore } from '@/stores/displays'
import { computed, onScopeDispose, watchEffect } from 'vue'
import { useI18n } from 'vue-i18n'

const { locale } = useI18n()
const config = useConfigStore()
const displays = useDisplaysStore()
const ui = useUiStore()

watchEffect(() => (config.locale = locale.value))
void config.load()
void config.findLeftover()

const listeners = [
  ipc.onConfigChanged(() => config.load()),
  ipc.onTrialEnded(config.onTrialEnded),
  ipc.onDisplaysChanged(() => displays.refresh()),
]
onScopeDispose(() => listeners.forEach(async (stop) => (await stop)()))

const isFiltered = computed(() => ui.onlyChanged && !!config.state?.tree)
const sections = computed(() => (isFiltered.value ? onlyChanged(config.sections) : config.sections))
/** The first section when the open one no longer exists, which an Umbriel update can cause. */
const active = computed(() => sections.value.find(({ id }) => id === ui.activeSection) ?? sections.value[0])
</script>

<template>
  <div class="h-screen text-sm">
    <StatusScreen v-if="config.status !== 'ready' || !config.state" />
    <div v-else class="mx-auto flex h-full max-w-[1240px] flex-col gap-4 px-4 pt-3">
      <AppHeader />
      <DiagnosticsBanner :state="config.state" />
      <div class="flex min-h-0 flex-1 gap-5 max-[760px]:flex-col">
        <AppSidebar :sections="sections" />
        <!-- The key starts every section at the top. -->
        <main
          :key="ui.query.trim() ? 'search' : ui.activeSection"
          class="min-h-0 min-w-0 flex-1 overflow-y-scroll pr-2 pb-16 pl-1"
        >
          <SearchResults v-if="ui.query.trim()" :sections="sections" :query="ui.query" />
          <AppSettingsPage v-else-if="ui.activeSection === APP_SETTINGS" />
          <SectionPage
            v-else-if="active"
            :section="active"
            :only-changed="isFiltered"
          />
        </main>
      </div>
      <SaveNotice />
    </div>
    <!-- Also when the settings can't be read, because the time runs all the same. -->
    <TrialDialog />
    <CloseDialog />
    <EveryWindowDialog />
    <UsesDialog />
  </div>
</template>
