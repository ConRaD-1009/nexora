<script setup lang="ts">
/** 为普通成员展示服务端允许读取的公开文件，不提供文件写操作。 */

import { computed, onMounted, ref } from 'vue'
import { api } from '../api'
import { errorText } from '../account/types'
import CollectionPanel from '../ui/CollectionPanel.vue'
import FileSymbol from './FileSymbol.vue'
import LoadingStatus from '../ui/LoadingStatus.vue'
import PageHeader from '../ui/PageHeader.vue'
import TaskFeedback from '../ui/TaskFeedback.vue'
import UiIcon from '../ui/UiIcon.vue'
import { displaySize } from './types'

type FileRow = { id:string; name:string; bytes:number }
const files = ref<FileRow[]>()
const query = ref('')
const matches = computed(() => files.value?.filter(file => file.name.toLowerCase().includes(query.value.trim().toLowerCase())) ?? [])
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
  <PageHeader title="FileDock 公开文件" :pending="loading && !!files" description="浏览并下载管理员已公开分发的文件。">
    <template #action><button type="button" :disabled="loading" @click="load"><UiIcon name="refresh" />刷新文件列表</button></template>
  </PageHeader>
  <TaskFeedback :message="error" tone="error" />
  <LoadingStatus v-if="loading && !files">正在获取文件…</LoadingStatus>
  <CollectionPanel v-if="files" v-model="query" kind="files" label="可下载文件" search="搜索公开文件"
    :count="matches.length" :total="files.length" empty-text="目前没有可下载的公开文件。">
    <li v-for="file in matches" :key="file.id" class="readonly-file">
      <FileSymbol :name="file.name" />
      <div class="collection-name"><strong>{{ file.name }}</strong><small class="data-number">{{ displaySize(file.bytes) }}</small></div>
      <a class="button-link" :href="'/api/files/' + file.id" :aria-label="'下载 ' + file.name" download><UiIcon name="download" />下载</a>
    </li>
  </CollectionPanel>
</template>
