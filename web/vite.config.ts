/** 声明 Nexora 前端的 Vite 构建入口与 Vue 单文件组件支持。 */

import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vite'

export default defineConfig({ plugins: [vue()] })
