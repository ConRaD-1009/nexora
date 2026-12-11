<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { api, ApiError } from '../api'
import DataList from '../ui/DataList.vue'
import PageHeader from '../ui/PageHeader.vue'
import StatusBadge from '../ui/StatusBadge.vue'
import TaskFeedback from '../ui/TaskFeedback.vue'

type Audit = { id:number; at:number; actor:string; action:string; target:string; result:'success'|'failure'; detail:string }
type Log = { id:number; at:number; level:'info'|'warning'|'error'; component:'service'|'notifications'; summary:string; detail:string; delivery_id:number|null }
const props = defineProps<{ kind:'audit'|'logs' }>()
const emit = defineEmits<{ back:[] }>()
const records = ref<(Audit | Log)[]>()
const loading = ref(false)
const problem = ref('')
const denied = ref(false)
const actor = ref('')
const result = ref('')
const level = ref('')
const component = ref('')
const applied = ref(false)
const audit = computed(() => props.kind === 'audit')
const title = computed(() => audit.value ? '审计' : '系统日志')
const headers = computed(() => audit.value ? ['时间','操作者','操作与对象','结果'] : ['时间','级别','组件','摘要'])
const levels = { info:'信息', warning:'警告', error:'错误' }
const components = { service:'Nexora 服务', notifications:'通知' }
const clock = new Intl.DateTimeFormat('zh-CN',{dateStyle:'short',timeStyle:'medium'})
const matches = computed(() => records.value?.length === 0)
const zero = computed(() => applied.value ? '没有符合筛选条件的记录。' : '尚无记录。')

async function search() {
  if (loading.value) return
  loading.value = true
  problem.value = ''
  const params = new URLSearchParams()
  const filters = audit.value ? { actor:actor.value.trim(), result:result.value } : { level:level.value, component:component.value }
  for (const [key, value] of Object.entries(filters)) if (value) params.set(key, value)
  try {
    records.value = await api('system/' + props.kind + (params.size ? '?' + params : ''))
    applied.value = params.size > 0
  } catch (reason) {
    records.value = undefined
    if (reason instanceof ApiError && [401,403].includes(reason.status)) denied.value = true
    else problem.value = reason instanceof Error ? reason.message : '获取记录失败。'
  } finally { loading.value = false }
}
function reset() {
  actor.value = result.value = level.value = component.value = ''
  void search()
}
onMounted(() => void search())
</script>

<template>
  <template v-if="denied">
    <PageHeader title="无权访问" description="只有管理员可以查看审计与系统日志。" />
    <section class="panel"><button class="primary" @click="emit('back')">返回工作台</button></section>
  </template>
  <template v-else>
    <PageHeader :title="title" :description="audit ? '查看人员执行的操作及其结果。' : '查看服务与通知组件的脱敏运行记录。'" />
    <section class="panel">
      <form class="operation-filters" @submit.prevent="search">
        <template v-if="audit">
          <label>操作者<input v-model="actor" maxlength="80" /></label>
          <label>结果<select v-model="result" aria-label="结果"><option value="">全部</option><option value="success">成功</option><option value="failure">失败</option></select></label>
        </template>
        <template v-else>
          <label>级别<select v-model="level" aria-label="级别"><option value="">全部</option><option value="info">信息</option><option value="warning">警告</option><option value="error">错误</option></select></label>
          <label>组件<select v-model="component" aria-label="组件"><option value="">全部</option><option value="service">Nexora 服务</option><option value="notifications">通知</option></select></label>
        </template>
        <div class="actions"><button type="submit" class="primary" :disabled="loading">应用筛选</button><button type="button" :disabled="loading" @click="reset">清除筛选</button></div>
      </form>
      <p class="muted">按时间倒序显示最近 50 条匹配的记录。</p>
      <TaskFeedback :message="problem" tone="error" />
      <button v-if="problem" :disabled="loading" @click="search">重新获取记录</button>
      <p v-if="loading && !records" role="status">正在获取记录…</p>
      <div v-if="records?.length" class="operations-grid operations-labels" aria-hidden="true"><span v-for="item in headers" :key="item">{{ item }}</span></div>
      <DataList v-if="records" :label="title + '记录'" :empty="matches" :empty-text="zero">
        <li v-for="item in records" :key="item.id" class="operations-grid">
          <time :datetime="new Date(item.at * 1000).toISOString()">{{ clock.format(new Date(item.at * 1000)) }}</time>
          <template v-if="'actor' in item">
            <strong>{{ item.actor }}</strong>
            <span>{{ item.action }} · {{ item.target }}</span>
            <StatusBadge :tone="item.result === 'success' ? 'success' : 'error'">{{ item.result === 'success' ? '成功' : '失败' }}</StatusBadge>
          </template>
          <template v-else>
            <StatusBadge :tone="item.level === 'info' ? 'info' : item.level">{{ levels[item.level] }}</StatusBadge>
            <strong>{{ components[item.component] }}</strong>
            <span>{{ item.summary }}</span>
          </template>
          <details class="operation-detail">
            <summary>查看详情</summary>
            <p>{{ item.detail }}</p>
            <a v-if="'delivery_id' in item && item.delivery_id" :href="'/settings/notifications?delivery=' + item.delivery_id">查看通知投递 #{{ item.delivery_id }}</a>
          </details>
        </li>
      </DataList>
    </section>
  </template>
</template>
