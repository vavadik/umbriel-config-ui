<script setup lang="ts">
import type { ConfigState } from '@/bindings/ConfigState'
import type { Diagnostic } from '@/bindings/Diagnostic'
import { CircleX, TriangleAlert } from '@lucide/vue'
import { useI18n } from 'vue-i18n'

defineProps<{ state: ConfigState }>()
const { t } = useI18n()

function place({ file, line }: Diagnostic): string {
  return [file, line].filter((part) => part !== null).join(':')
}
</script>

<template>
  <div v-if="!state.is_user_config" class="bg-card rounded-lg border px-3.5 py-3">
    {{ t('notices.packaged', { file: state.config_path }) }}
  </div>
  <div
    v-if="state.diagnostics.length > 0 || state.tree_error"
    role="alert"
    class="bg-card border-warning max-h-60 shrink-0 overflow-auto rounded-lg border px-3.5 py-3"
  >
    <p class="font-semibold">{{ t('notices.problems') }}</p>
    <ul>
      <li v-for="(diagnostic, index) in state.diagnostics" :key="index" class="mt-1 wrap-anywhere">
        <CircleX
          v-if="diagnostic.severity === 'error'"
          role="img"
          :aria-label="t('notices.error')"
          class="text-destructive mr-1.5 inline size-4"
        />
        <TriangleAlert v-else role="img" :aria-label="t('notices.warning')" class="text-warning mr-1.5 inline size-4" />
        <span>{{ diagnostic.message }}</span>
        <code class="text-muted-foreground ml-2 text-xs">{{ place(diagnostic) }}</code>
      </li>
      <li v-if="state.tree_error && state.diagnostics.length === 0" class="mt-1 wrap-anywhere whitespace-pre-wrap">
        {{ t(`messages.${state.tree_error.code}.body`, state.tree_error.params) }}
      </li>
    </ul>
    <p v-if="state.diagnostics.some(({ severity }) => severity === 'error')" class="mt-2">{{ t('notices.outdated') }}</p>
    <p v-if="state.tree_error" class="text-muted-foreground mt-2">{{ t('notices.noOrigins') }}</p>
  </div>
</template>
