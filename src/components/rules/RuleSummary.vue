<script setup lang="ts">
import type { Setting } from '@/lib/sections'
import { summary, type Part } from '@/lib/summary'
import { formatToml } from '@/lib/toml'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

const props = defineProps<{ list: string; value: unknown; settings: Setting[] }>()
const { t } = useI18n()

const parts = computed(() => summary(props.value, props.settings))
const name = computed(() => (Object(props.value).name as string | undefined) || null)

const plain = (value: unknown) => (typeof value === 'string' ? value : formatToml(value))

function text({ label, value, isOff }: Part, or = false): string {
  if (isOff) return t('rules.off', { label })
  if (value === null) return label
  const texts = (Array.isArray(value) ? value : [value]).map(plain)
  return `${label} ${texts.join(or ? t('rules.or') : ' ')}`
}

const when = computed(() => {
  if (parts.value.when.length) return parts.value.when.map((part) => text(part, true)).join(', ')
  return t(props.list === 'layer_rule' ? 'rules.everyLayer' : 'rules.everyWindow')
})
const then = computed(() => {
  const { then, more } = parts.value
  const texts = then.map((part) => text(part))
  if (more) texts.push(t('rules.more', { count: more }))
  return texts.join(', ') || t('rules.nothing')
})
</script>

<template>
  <!-- The spaces are written out, because Vue drops those between lines. -->
  <span v-if="name" data-name>{{ `${t('rules.name', { name })} ` }}</span>
  <span :class="{ 'text-muted-foreground italic': !parts.when.length }">{{ `${when} ` }}</span>
  <span class="text-muted-foreground font-normal">{{ t('rules.effects', { then }) }}</span>
</template>
