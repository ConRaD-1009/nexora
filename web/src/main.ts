import { createApp } from 'vue'
import App from './App.vue'
import ConsentPage from './authdock/ConsentPage.vue'
import PublicFile from './files/PublicFile.vue'
import './style.css'

createApp(/^\/oidc\/interaction\/[^/]+$/.test(location.pathname) ? ConsentPage : /^\/share\/files\/[^/]+$/.test(location.pathname) ? PublicFile : App).mount('#app')
