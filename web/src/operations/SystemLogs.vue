<script setup lang="ts">
/** 按关键字、级别、来源和时间窗口浏览结构化日志，并按游标加载早期记录。 */

import { computed, nextTick, onMounted, ref } from 'vue'
import { api, ApiError } from '../api'
import PageHeader from '../ui/PageHeader.vue'
import StatusBadge from '../ui/StatusBadge.vue'
import TaskFeedback from '../ui/TaskFeedback.vue'
import UiIcon from '../ui/UiIcon.vue'
import UiSpinner from '../ui/UiSpinner.vue'

const emit = defineEmits<{ back: [] }>()
const levels = { info:'信息', warning:'警告', error:'错误' }
const components = { service:'Nexora 服务', notifications:'通知' }
const ranges = {
  '15m': { label:'最近 15 分钟', seconds:900 },
  '1h': { label:'最近 1 小时', seconds:3600 },
  '24h': { label:'最近 24 小时', seconds:86400 },
  '7d': { label:'最近 7 天', seconds:604800 },
  all: { label:'全部时间', seconds:0 },
}
type Level = keyof typeof levels
type Component = keyof typeof components
type Filters = { term:string; level:''|Level; component:''|Component; range:keyof typeof ranges }
type Log = { id:number; at:number; level:Level; component:Component; summary:string; detail:string; delivery_id:number|null }
type Search = { filters:Filters; since:number; more:boolean }

const pageSize = 50
const defaults = (): Filters => ({term:'',level:'',component:'',range:'24h'})
const draft = ref(defaults())
const applied = ref(defaults())
const start = ref(0)
const rows = ref<Log[]>()
const hasMore = ref(false)
const busy = ref<'new'|'more'>()
const failure = ref('')
const denied = ref(false)
const expanded = ref<number>()
let retrySearch: Search | undefined

const filterChanged = computed(() => JSON.stringify({...draft.value,term:draft.value.term.trim()}) !== JSON.stringify(applied.value))
const filterActive = computed(() => Boolean(applied.value.term || applied.value.level || applied.value.component))
const clock = new Intl.DateTimeFormat('zh-CN',{
  year:'numeric',month:'2-digit',day:'2-digit',hour:'2-digit',minute:'2-digit',second:'2-digit',hourCycle:'h23',
})
const localTime = clock.resolvedOptions().timeZone
const selectedFilters = computed(() => [
  ranges[applied.value.range].label,
  applied.value.level ? levels[applied.value.level] : '',
  applied.value.component ? components[applied.value.component] : '',
  applied.value.term ? '搜索「' + applied.value.term + '」' : '',
].filter(Boolean).join(' · '))
const announcement = computed(() => busy.value === 'more' ? '正在加载更早的日志…' : busy.value ? '正在获取日志…' : rows.value ? '已显示 ' + rows.value.length + ' 条' : '')

// 同一次查询固定时间窗口的起点，加载更早记录时沿用该起点。
function begin(filters:Filters) {
  const seconds = ranges[filters.range].seconds
  return search({filters:{ ...filters, term:filters.term.trim() }, since:seconds ? Math.floor(Date.now()/1000) - seconds : 0, more:false})
}

async function search(request:Search) {
  if (busy.value) return
  const before = request.more ? rows.value?.at(-1) : undefined
  if (request.more && !before) return
  const { filters, since } = request
  // 额外读取一条判断是否有下一页，不把探测记录追加进列表。
  const params = new URLSearchParams({limit:String(pageSize + 1)})
  if (filters.term) params.set('q', filters.term)
  if (filters.level) params.set('level', filters.level)
  if (filters.component) params.set('component', filters.component)
  if (since) params.set('since', String(since))
  if (before) {
    params.set('before_at', String(before.at))
    params.set('before_id', String(before.id))
  }
  failure.value = ''
  busy.value = request.more ? 'more' : 'new'
  let firstNew: number | undefined
  try {
    const batch = await api<Log[]>('system/logs?' + params.toString())
    const visible = batch.slice(0,pageSize)
    if (request.more) {
      firstNew = visible[0]?.id
      rows.value = [...(rows.value ?? []), ...visible]
    } else {
      applied.value = {...filters}
      start.value = since
      rows.value = visible
      if (!visible.some(item => item.id === expanded.value)) expanded.value = undefined
    }
    hasMore.value = batch.length > pageSize
    retrySearch = undefined
  } catch (error) {
    retrySearch = request
    if (error instanceof ApiError && [401,403].includes(error.status)) {
      rows.value = undefined
      denied.value = true
    } else {
      failure.value = '获取日志失败。' + (rows.value ? '已保留之前的结果。' : '请重试。')
    }
  } finally {
    busy.value = undefined
  }
  // 键盘触发加载更多后，将焦点移到第一条新增记录。
  if (firstNew !== undefined) {
    await nextTick()
    document.getElementById('log-message-' + firstNew)?.focus()
  }
}

function reset(range:Filters['range'] = '24h') {
  draft.value = {...defaults(), range}
  void begin(draft.value)
}
onMounted(() => void begin(applied.value))
</script>

<template>
  <template v-if="denied">
    <PageHeader title="无权访问" description="只有管理员可以查看系统日志。" />
    <section class="panel"><button type="button" @click="emit('back')">返回工作台</button></section>
  </template>
  <template v-else>
    <PageHeader title="系统日志" description="检索 Nexora 服务和通知组件的运行事件。">
      <template #action>
        <button type="button" :disabled="Boolean(busy)" @click="begin(applied)">
          <UiIcon name="refresh" />刷新日志
        </button>
      </template>
    </PageHeader>
    <div class="stack">
      <section class="panel" aria-label="日志查询">
        <form @submit.prevent="begin(draft)">
          <fieldset class="log-filters" :disabled="Boolean(busy)">
            <legend class="sr-only">筛选日志</legend>
            <div class="log-filter-field log-keyword">
              <label for="log-keyword">关键词</label>
              <input id="log-keyword" v-model="draft.term" type="search" placeholder="搜索消息或详情" maxlength="120" />
            </div>
            <div class="log-filter-field">
              <label for="log-time-range">时间范围</label>
              <select id="log-time-range" v-model="draft.range">
                <option v-for="(range, key) in ranges" :key="key" :value="key">{{ range.label }}</option>
              </select>
            </div>
            <div class="log-filter-field">
              <label for="log-level">级别</label>
              <select id="log-level" v-model="draft.level">
                <option value="">全部级别</option>
                <option v-for="(label, key) in levels" :key="key" :value="key">{{ label }}</option>
              </select>
            </div>
            <div class="log-filter-field">
              <label for="log-source">来源</label>
              <select id="log-source" v-model="draft.component">
                <option value="">全部来源</option>
                <option v-for="(label, key) in components" :key="key" :value="key">{{ label }}</option>
              </select>
            </div>
            <div class="actions">
              <button type="submit" class="primary">查询日志</button>
              <button type="button" @click="reset()">重置</button>
            </div>
          </fieldset>
          <p v-if="filterChanged" class="field-hint">筛选条件尚未应用。</p>
        </form>
      </section>

      <section class="panel log-results" aria-labelledby="log-results-title">
        <header class="log-results-header">
          <div>
            <h2 id="log-results-title">日志记录</h2>
            <p class="muted log-query-summary">{{ selectedFilters }} · 最新优先 · {{ localTime }}</p>
          </div>
          <span class="muted data-number log-status" role="status"><UiSpinner v-if="busy" />{{ announcement }}</span>
        </header>
        <div v-if="failure" class="log-result-feedback">
          <TaskFeedback :message="failure" tone="error" />
          <button v-if="retrySearch" type="button" :disabled="Boolean(busy)" @click="search(retrySearch)">重试获取</button>
        </div>
        <div v-if="rows?.length === 0" class="log-result-feedback">
          <p v-if="filterActive">没有符合当前条件的日志。试试清除关键词、级别或来源。</p>
          <p v-else-if="applied.range !== 'all'">此时间范围内没有日志。</p>
          <p v-else>尚无系统日志。</p>
          <button v-if="filterActive || applied.range !== 'all'" type="button" :disabled="Boolean(busy)" @click="reset('all')">查看全部日志</button>
        </div>
        <table v-if="rows?.length" class="log-table" role="table" aria-labelledby="log-results-title" :aria-busy="Boolean(busy)">
          <thead role="rowgroup">
            <tr role="row">
              <th scope="col" role="columnheader" aria-sort="descending">时间</th>
              <th scope="col" role="columnheader">级别</th>
              <th scope="col" role="columnheader">来源</th>
              <th scope="col" role="columnheader">消息</th>
            </tr>
          </thead>
          <tbody role="rowgroup">
            <template v-for="item in rows" :key="item.id">
              <tr class="log-entry" :class="{'log-entry-open':expanded === item.id}" role="row">
                <td class="log-time" role="cell"><time :datetime="new Date(item.at * 1000).toISOString()">{{ clock.format(item.at * 1000) }}</time></td>
                <td class="log-level" role="cell"><StatusBadge :tone="item.level">{{ levels[item.level] }}</StatusBadge></td>
                <td class="log-source" role="cell">{{ components[item.component] }}</td>
                <td class="log-message" role="cell">
                  <button :id="'log-message-' + item.id" type="button" class="log-toggle" :aria-expanded="expanded === item.id"
                    :aria-controls="expanded === item.id ? 'log-detail-' + item.id : undefined"
                    @click="expanded = expanded === item.id ? undefined : item.id">
                    <span>{{ item.summary }}</span><UiIcon name="chevron" />
                  </button>
                </td>
              </tr>
              <tr v-if="expanded === item.id" class="log-detail-row" role="row">
                <td :id="'log-detail-' + item.id" colspan="4" role="cell">
                  <dl class="log-detail">
                    <div><dt>日志编号</dt><dd class="data-number">#{{ item.id }}</dd></div>
                    <div><dt>详情</dt><dd class="log-detail-text">{{ item.detail }}</dd></div>
                  </dl>
                  <a v-if="item.delivery_id" :href="'/settings/notifications?delivery=' + item.delivery_id">查看通知投递 #{{ item.delivery_id }}</a>
                </td>
              </tr>
            </template>
          </tbody>
        </table>
        <footer v-if="hasMore" class="log-results-footer">
          <button type="button" :disabled="Boolean(busy)" @click="search({filters:applied,since:start,more:true})">加载更早日志</button>
        </footer>
      </section>
    </div>
  </template>
</template>
