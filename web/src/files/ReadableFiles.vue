<script setup lang="ts">
/** 为普通成员展示服务端允许读取的公开文件，不提供文件写操作。 */

import { onMounted, ref } from 'vue'
import { api } from '../api'
import { errorText } from '../account/types'
import DataList from '../ui/DataList.vue'
import PageHeader from '../ui/PageHeader.vue'
import TaskFeedback from '../ui/TaskFeedback.vue'
import UiIcon from '../ui/UiIcon.vue'
import { displaySize } from './types'

type FileRow = { id:string; name:string; bytes:number }
const files = ref<FileRow[]>()
const loading = ref(false)
const error = ref('')

async function load() {
  if (loading.value) return
  loading.value = true
  error.value = ''
  try { files.value = await api<FileRow[]>('files/readable') }
  catch (cause) { files.value = undefined; error.value = errorText(cause) }
  finally { loading.value = false }
}
onMounted(load)
</script>

<template>
  <PageHeader title="FileDock 公开文件" description="只读。可浏览和下载管理员已公开分发的文件。">
    <template #action><button type="button" :disabled="loading" @click="load">刷新文件列表</button></template>
  </PageHeader>
  <section class="panel" aria-label="公开文件">
    <TaskFeedback :message="error" tone="error" />
    <p v-if="loading && !files" role="status">正在获取文件…</p>
    <DataList v-if="files" label="可下载文件" :empty="!files.length" empty-text="目前没有可下载的公开文件。">
      <li v-for="file in files" :key="file.id" class="readonly-file">
        <UiIcon name="file" />
        <div class="readonly-file-name"><strong>{{ file.name }}</strong><small class="data-number">{{ displaySize(file.bytes) }}</small></div>
        <a :href="'/api/files/' + file.id" :aria-label="'下载 ' + file.name">下载</a>
      </li>
    </DataList>
  </section>
</template>
