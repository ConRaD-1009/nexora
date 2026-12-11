import { createApp } from 'vue'
import App from './App.vue'
import OidcInteraction from './OidcInteraction.vue'
import './style.css'

createApp(location.pathname.startsWith('/oidc/interaction/') ? OidcInteraction : App).mount('#app')
