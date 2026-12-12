<script setup lang="ts">
/** 显示公开链接的文件详情，不依赖登录后的工作台导航。 */

import { onMounted, ref } from 'vue'
import { api } from '../api'
import AppShell from '../ui/AppShell.vue'
import PageHeader from '../ui/PageHeader.vue'
import UiIcon from '../ui/UiIcon.vue'
import FileSymbol from './FileSymbol.vue'
import { displaySize } from './types'

const id = location.pathname.split('/').at(-1) ?? ''
const loading = ref(true)
const file = ref<{name:string; bytes:number}>()
onMounted(async () => {
  try {
    if (/^[a-f0-9]{64}$/.test(id)) file.value = await api('public/files/' + id)
  } catch { /* A public visitor has no access to private state. */ }
  finally { loading.value = false }
})
</script>

<template>
  <AppShell :authenticated="false" :groups="[]" current="" title="公开下载">
    <section class="panel public-file">
      <PageHeader :pending="loading" :title="loading ? '正在加载文件' : file ? '公开下载' : '文件不可用'" />
      <template v-if="file">
        <div class="file-preview">
          <FileSymbol :name="file.name" />
          <strong>{{ file.name }}</strong>
          <span class="data-number muted">{{ displaySize(file.bytes) }}</span>
        </div>
        <a class="button-link primary" :href="'/public/files/' + id" download><UiIcon name="download" />下载文件</a>
      </template>
    </section>
  </AppShell>
</template>
