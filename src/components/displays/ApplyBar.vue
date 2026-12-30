<script setup lang="ts">
import MessageBox from '@/components/settings/MessageBox.vue'
import { Button } from '@/components/ui/button'
import type { Failure } from '@/lib/ipc'
import { useDisplaysStore } from '@/stores/displays'
import { ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
const store = useDisplaysStore()

const failure = shallowRef<Failure | null>(null)
const isBusy = ref(false)
watch(() => store.waiting, () => (failure.value = null))

async function apply() {
  isBusy.value = true
  failure.value = await store.apply()
  isBusy.value = false
}
</script>

<template>
  <!-- Part of the page, so at the end of it nothing is covered. -->
  <div
    v-if="store.waiting.length"
    data-waiting
    role="region"
    :aria-label="t('displays.waiting')"
    class="bg-popover text-popover-foreground border-primary sticky bottom-2 z-30 mt-4 rounded-lg border px-3.5 py-2.5 shadow-lg"
  >
    <div class="flex items-center gap-3">
      <div class="min-w-0 flex-1">
        <p class="font-semibold">{{ t('displays.waiting') }}</p>
        <p v-for="{ display, keys } in store.waiting" :key="display.name" class="text-muted-foreground wrap-anywhere">
          {{ t('displays.waitingFor', { name: display.label, keys: keys.map((key) => t(`displays.keys.${key}`)).join(', ') }) }}
        </p>
      </div>
      <Button variant="outline" :disabled="isBusy" @click="store.discard()">{{ t('displays.discard') }}</Button>
      <Button :disabled="isBusy" @click="apply">{{ t('displays.apply') }}</Button>
    </div>
    <MessageBox v-if="failure" :message="failure" class="mt-2" />
  </div>
</template>
