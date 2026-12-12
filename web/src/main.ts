/** 按当前路径选择工作台、OIDC 授权页或独立公开下载页，再挂载对应根组件。 */

import { createApp } from 'vue'
import App from './App.vue'
import ConsentPage from './authdock/ConsentPage.vue'
import PublicFile from './files/PublicFile.vue'
import './style.css'
import './tools.css'

createApp(/^\/oidc\/interaction\/[^/]+$/.test(location.pathname) ? ConsentPage : /^\/share\/files\/[^/]+$/.test(location.pathname) ? PublicFile : App).mount('#app')
