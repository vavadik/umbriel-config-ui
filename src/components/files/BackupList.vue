<script setup lang="ts">
import type { BackupInfo } from '@/bindings/BackupInfo'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { formatTime } from '@/lib/dates'
import { ipc } from '@/lib/ipc'
import { useConfigStore } from '@/stores/config'
import { shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'

const emit = defineEmits<{ restore: [backup: BackupInfo] }>()
const { t } = useI18n()
const config = useConfigStore()

const backups = shallowRef<BackupInfo[] | null>(null)
// A save may have made a new one.
watch(
  () => config.state,
  async () => (backups.value = await ipc.listBackups().catch(() => [])),
  { immediate: true },
)
</script>

<template>
  <p v-if="backups?.length === 0" class="text-muted-foreground">{{ t('files.noBackups') }}</p>
  <ul v-else-if="backups" class="bg-card rounded-lg border px-3.5 py-1">
    <li v-for="backup in backups" :key="backup.id" data-backup class="flex flex-wrap items-center gap-2 py-2">
      <span>{{ formatTime(backup.created) }}</span>
      <span class="text-muted-foreground" :title="backup.files.join('\n')">{{ t('files.count', backup.files.length) }}</span>
      <Badge v-if="backup.is_first" variant="secondary" :title="t('files.firstHelp')">{{ t('files.first') }}</Badge>
      <Button
        size="sm"
        variant="outline"
        class="ml-auto"
        :aria-label="t('files.restoreFrom', { time: formatTime(backup.created) })"
        @click="emit('restore', backup)"
      >
        {{ t('files.restore') }}
      </Button>
    </li>
  </ul>
</template>
