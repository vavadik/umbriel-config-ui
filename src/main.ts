import { createPinia } from 'pinia'
import { createApp } from 'vue'
import App from './App.vue'
import './assets/main.css'
import { createAppI18n } from './i18n'
import { startThemeSync } from './lib/theme'

startThemeSync().catch((error) => console.error('Could not follow the colors of Umbriel', error))

createApp(App).use(createPinia()).use(createAppI18n()).mount('#app')
