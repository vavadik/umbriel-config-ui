<script setup lang="ts">
import type { ConfigFile } from '@/bindings/ConfigFile'
import type { IncludeLine } from '@/bindings/IncludeLine'
import EntryMenu, { type MenuItem } from '@/components/lists/EntryMenu.vue'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { ipc, toFailure } from '@/lib/ipc'
import { useConfigStore } from '@/stores/config'
import { computed, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import IncludeDialog from './IncludeDialog.vue'

const { t } = useI18n()
const config = useConfigStore()
const dialog = useTemplateRef('dialog')

const canChange = computed(() => !!config.state?.is_user_config)

const rows = computed(() => {
  const { files = [], includes = [] } = config.state?.tree ?? {}
  return files.map((file) => {
    const line = includes.find((line) => line.to === file.path)
    // Without its own file, nothing that the app saved would be used.
    if (!line || !canChange.value || file.owner === 'app') return { file, items: [], fixedBy: null }
    const isFixed = files.some((other) => other.path === line.from && other.read_only)
    return { file, items: isFixed ? [] : itemsFor(file, line, includes), fixedBy: isFixed ? line.from : null }
  })
})

function itemsFor(file: ConfigFile, line: IncludeLine, includes: IncludeLine[]): MenuItem[] {
  const { from, raw, optional } = line
  const list = includes.filter((other) => other.from === from && other.optional === optional)
  const index = list.indexOf(line)
  const move = (before: string | null) => dialog.value?.open({ kind: 'move', from, raw, before }, t('files.moveHelp'))
  const removeHelp = t('files.removeHelp', { file: file.path })
  return [
    { label: t('files.moveUp'), disabled: index === 0, run: () => move(list[index - 1]!.raw) },
    { label: t('files.moveDown'), disabled: index === list.length - 1, run: () => move(list[index + 2]?.raw ?? null) },
    {
      label: t('files.remove'),
      run: () =>
        dialog.value?.open(
          { kind: 'remove', from, raw },
          file.owner === 'noctalia' ? `${removeHelp} ${t('files.removeNoctalia')}` : removeHelp,
        ),
    },
  ]
}

async function add() {
  const path = await ipc.chooseFile(t('files.chooseFile'), config.state!.config_path)
  if (path) dialog.value?.open({ kind: 'add', path }, t('files.addHelp', { file: path }))
}

async function openFile(path: string) {
  await ipc.openFile(path).catch((reason) => (config.notice = { kind: 'failed', failure: toFailure(reason) }))
}
</script>

<template>
  <div class="mb-3 flex items-center gap-5">
    <p class="text-muted-foreground flex-1">{{ t('files.help') }}</p>
    <Button v-if="canChange" variant="outline" @click="add">{{ t('files.add') }}</Button>
  </div>
  <ol class="bg-card rounded-lg border px-3.5 py-1">
    <li v-for="{ file, items, fixedBy } in rows" :key="file.path" data-file class="flex flex-wrap items-center gap-2 py-2">
      <div class="mr-auto">
        <code class="wrap-anywhere">{{ file.path }}</code>
        <p v-if="fixedBy" class="text-muted-foreground text-xs wrap-anywhere">{{ t('files.fixed', { file: fixedBy }) }}</p>
      </div>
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
      <!-- Keeps the buttons in line. -->
      <span class="flex w-7 justify-center">
        <EntryMenu v-if="items.length" :label="t('files.change', { file: file.path })" :items="items" />
      </span>
    </li>
  </ol>
  <IncludeDialog ref="dialog" />
</template>
