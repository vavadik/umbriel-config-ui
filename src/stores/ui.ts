import { defineStore } from 'pinia'
import { ref } from 'vue'

/** The page with the app's own settings. The hyphen keeps it apart from Umbriel's sections. */
export const APP_SETTINGS = 'app-settings'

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
