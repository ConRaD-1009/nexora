<script setup lang="ts">
/** 按操作者和结果查询审计记录，并展开单条记录的处理详情。 */

import { computed, onMounted, ref } from 'vue'
import { api, ApiError } from '../api'
import DataList from '../ui/DataList.vue'
import LoadingStatus from '../ui/LoadingStatus.vue'
import PageHeader from '../ui/PageHeader.vue'
import StatusBadge from '../ui/StatusBadge.vue'
import TaskFeedback from '../ui/TaskFeedback.vue'

type Audit = { id:number; at:number; actor:string; action:string; target:string; result:'success'|'failure'; detail:string }
const emit = defineEmits<{ back:[] }>()
const records = ref<Audit[]>()
const loading = ref(false)
const problem = ref('')
const denied = ref(false)
const actor = ref('')
const result = ref('')
const applied = ref(false)
const headers = ['时间','操作者','操作与对象','结果']
const clock = new Intl.DateTimeFormat('zh-CN',{dateStyle:'short',timeStyle:'medium'})
const matches = computed(() => records.value?.length === 0)
const zero = computed(() => applied.value ? '没有符合筛选条件的记录。' : '尚无记录。')

// 只有查询成功才更新筛选状态，区分没有记录和没有匹配结果。
async function search() {
  if (loading.value) return
  loading.value = true
  problem.value = ''
  const params = new URLSearchParams()
  const filters = { actor:actor.value.trim(), result:result.value }
  for (const [key, value] of Object.entries(filters)) if (value) params.set(key, value)
  try {
    records.value = await api('system/audit' + (params.size ? '?' + params : ''))
    applied.value = params.size > 0
  } catch (reason) {
    records.value = undefined
    if (reason instanceof ApiError && [401,403].includes(reason.status)) denied.value = true
    else problem.value = reason instanceof Error ? reason.message : '获取记录失败。'
  } finally { loading.value = false }
}
function reset() {
  actor.value = result.value = ''
  void search()
}
onMounted(() => void search())
</script>

<template>
  <template v-if="denied">
    <PageHeader title="无权访问" description="只有管理员可以查看审计。" />
    <section class="panel"><button class="primary" @click="emit('back')">返回设置</button></section>
  </template>
  <template v-else>
    <PageHeader title="审计" :pending="loading && !!records" description="查看人员执行的操作及其结果。" />
    <section class="panel">
      <form class="operation-filters" @submit.prevent="search">
        <label>操作者<input v-model="actor" maxlength="80" /></label>
        <label>结果<select v-model="result" aria-label="结果"><option value="">全部</option><option value="success">成功</option><option value="failure">失败</option></select></label>
        <div class="actions"><button type="submit" class="primary" :disabled="loading">应用筛选</button><button type="button" :disabled="loading" @click="reset">清除筛选</button></div>
      </form>
      <p class="muted">按时间倒序显示最近 50 条匹配的记录。</p>
      <TaskFeedback :message="problem" tone="error" />
      <button v-if="problem" :disabled="loading" @click="search">重新获取记录</button>
      <LoadingStatus v-if="loading && !records">正在获取记录…</LoadingStatus>
      <div v-if="records?.length" class="operations-grid operations-labels" aria-hidden="true"><span v-for="item in headers" :key="item">{{ item }}</span></div>
      <DataList v-if="records" label="审计记录" :empty="matches" :empty-text="zero">
        <li v-for="item in records" :key="item.id" class="operations-grid">
          <time :datetime="new Date(item.at * 1000).toISOString()">{{ clock.format(new Date(item.at * 1000)) }}</time>
          <strong>{{ item.actor }}</strong>
          <span>{{ item.action }} · {{ item.target }}</span>
          <StatusBadge :tone="item.result === 'success' ? 'success' : 'error'">{{ item.result === 'success' ? '成功' : '失败' }}</StatusBadge>
          <details class="operation-detail">
            <summary>查看详情</summary>
            <p>{{ item.detail }}</p>
          </details>
        </li>
      </DataList>
    </section>
  </template>
</template>
