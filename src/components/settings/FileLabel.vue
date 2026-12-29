<script setup lang="ts">
import { Badge } from '@/components/ui/badge'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

const props = defineProps<{ file: string; line: number }>()
const { t } = useI18n()

const name = computed(() => props.file.split('/').at(-1))
</script>

<template>
  <Badge variant="secondary" class="text-muted-foreground" :title="t('setting.setIn', { file, line })">{{ name }}</Badge>
</template>
