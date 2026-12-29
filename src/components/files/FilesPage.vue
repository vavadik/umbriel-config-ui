<script setup lang="ts">
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { ipc, toFailure } from '@/lib/ipc'
import { useConfigStore } from '@/stores/config'
import { computed, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import BackupList from './BackupList.vue'
import ExportDialog from './ExportDialog.vue'
import ImportDialog from './ImportDialog.vue'

const { t } = useI18n()
const config = useConfigStore()
const exporting = useTemplateRef('exporting')
const importing = useTemplateRef('importing')

/** Umbriel's packaged config is on every computer. */
const canExport = computed(() => !!config.state?.tree && config.state.is_user_config)

async function chooseImport() {
  const path = await ipc.chooseFile(t('files.chooseImport'), null)
  if (path) await importing.value?.open({ kind: 'file', path })
}

async function openFile(path: string) {
  await ipc.openFile(path).catch((reason) => (config.notice = { kind: 'failed', failure: toFailure(reason) }))
}
</script>

<template>
  <div class="flex flex-col gap-8">
    <section class="bg-card flex flex-col gap-3 rounded-lg border px-3.5 py-3">
      <div class="flex items-center gap-5">
        <p class="text-muted-foreground flex-1">{{ t('files.exportHelp') }}</p>
        <Button variant="outline" :disabled="!canExport" @click="exporting?.open()">{{ t('files.export') }}</Button>
      </div>
      <div class="flex items-center gap-5 border-t pt-3">
        <p class="text-muted-foreground flex-1">{{ t('files.importHelp') }}</p>
        <Button variant="outline" @click="chooseImport">{{ t('files.import') }}</Button>
      </div>
    </section>

    <section>
      <h3 class="mb-1 text-base font-semibold">{{ t('files.title') }}</h3>
      <p v-if="!config.state?.tree" class="text-muted-foreground">{{ t('files.unknown') }}</p>
      <template v-else>
        <p class="text-muted-foreground mb-3">{{ t('files.help') }}</p>
        <ol class="bg-card rounded-lg border px-3.5 py-1">
          <li v-for="file in config.state.tree.files" :key="file.path" class="flex flex-wrap items-center gap-2 py-2">
            <code class="mr-auto wrap-anywhere">{{ file.path }}</code>
            <Badge v-if="!file.exists" variant="outline" class="border-warning">{{ t('files.missing') }}</Badge>
            <Badge v-if="file.optional" variant="outline">{{ t('files.optional') }}</Badge>
            <Badge variant="secondary">{{ t(`files.owner.${file.owner}`) }}</Badge>
            <Button
              v-if="file.exists"
              size="sm"
              variant="outline"
              :aria-label="t('files.openFile', { file: file.path })"
              @click="openFile(file.path)"
            >
              {{ t('files.open') }}
            </Button>
          </li>
        </ol>
      </template>
    </section>

    <section>
      <h3 class="mb-1 text-base font-semibold">{{ t('files.backups') }}</h3>
      <p class="text-muted-foreground mb-3">{{ t('files.backupsHelp') }}</p>
      <BackupList @restore="({ id }) => importing?.open({ kind: 'backup', id })" />
    </section>
    <ExportDialog ref="exporting" />
    <ImportDialog ref="importing" />
  </div>
</template>
