<script setup lang="ts">
import { Button } from '@/components/ui/button'
import { ChevronRight } from '@lucide/vue'
import { ref, useId } from 'vue'

const props = defineProps<{ title: string; count: number; open: boolean }>()
const isOpen = ref(props.open)
const id = useId()
</script>

<template>
  <section>
    <h3>
      <Button
        variant="ghost"
        class="-ml-2 justify-start gap-1.5 px-2 font-semibold aria-expanded:not-hover:bg-transparent"
        :aria-expanded="isOpen"
        :aria-controls="id"
        @click="isOpen = !isOpen"
      >
        <ChevronRight aria-hidden="true" class="transition-transform motion-reduce:transition-none" :class="{ 'rotate-90': isOpen }" />
        {{ title }}
        <span class="text-muted-foreground font-normal">{{ count }}</span>
      </Button>
    </h3>
    <!-- Only drawn when open, because there can be hundreds. -->
    <ul :id="id" class="flex flex-col gap-1.5 pt-1 pl-5.5" :class="{ hidden: !isOpen }"><slot v-if="isOpen" /></ul>
  </section>
</template>
