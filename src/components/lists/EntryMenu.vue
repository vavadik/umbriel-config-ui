<script setup lang="ts">
import { Button } from '@/components/ui/button'
import { Ellipsis } from '@lucide/vue'
import { DropdownMenuContent, DropdownMenuItem, DropdownMenuPortal, DropdownMenuRoot, DropdownMenuTrigger } from 'reka-ui'
import type { Component } from 'vue'

export interface MenuItem {
  label: string
  disabled?: boolean
  run: () => void
}

withDefaults(defineProps<{ label: string; items: MenuItem[]; icon?: Component }>(), { icon: () => Ellipsis })
</script>

<template>
  <DropdownMenuRoot :modal="false">
    <DropdownMenuTrigger as-child>
      <Button size="icon-sm" variant="ghost" :aria-label="label"><component :is="icon" aria-hidden="true" /></Button>
    </DropdownMenuTrigger>
    <DropdownMenuPortal>
      <DropdownMenuContent
        align="end"
        :side-offset="4"
        class="bg-popover text-popover-foreground ring-foreground/10 z-50 min-w-36 rounded-lg p-1 text-sm shadow-md ring-1"
      >
        <DropdownMenuItem
          v-for="item in items"
          :key="item.label"
          :disabled="item.disabled"
          class="data-highlighted:bg-accent data-highlighted:text-accent-foreground cursor-pointer rounded-md px-2 py-1.5 outline-none data-disabled:cursor-default data-disabled:opacity-50"
          @select="item.run()"
        >
          {{ item.label }}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenuPortal>
  </DropdownMenuRoot>
</template>
