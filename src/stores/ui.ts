import { defineStore } from 'pinia'
import { ref } from 'vue'

export const useUiStore = defineStore('ui', () => {
  const activeSection = ref('appearance')
  const query = ref('')
  const onlyChanged = ref(false)

  function openSection(id: string) {
    activeSection.value = id
    query.value = ''
  }

  return { activeSection, query, onlyChanged, openSection }
})
