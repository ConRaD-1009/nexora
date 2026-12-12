<script setup lang="ts">
/** 管理系统通知、通道草稿和近期投递记录，分开表示入队、接受与失败。 */

import { computed, nextTick, onMounted, onUnmounted, reactive, ref } from 'vue'
import { api } from './api'
import ConfirmDialog, { type Confirmation } from './ui/ConfirmDialog.vue'
import DataList from './ui/DataList.vue'
import FieldHelp from './ui/FieldHelp.vue'
import LoadingStatus from './ui/LoadingStatus.vue'
import SettingSwitch from './ui/SettingSwitch.vue'
import SettingsRow from './ui/SettingsRow.vue'
import StatusBadge from './ui/StatusBadge.vue'
import TaskButton from './ui/TaskButton.vue'
import TaskFeedback from './ui/TaskFeedback.vue'

const names = ['bark', 'webhook', 'smtp'] as const
type Name = typeof names[number]
type SecretMode = 'keep' | 'replace' | 'clear'
type Channel = { name:Name; enabled:boolean }
type Delivery = {
  id:number; channel:Name; test:boolean; event:'file_saved' | 'auth_granted'
  status:'pending' | 'accepted' | 'failed' | 'cancelled'; attempts:number; created_at:number|null; failure:string|null
}
const labels = { bark:'Bark', webhook:'HTTPS Webhook', smtp:'SMTP' }
const statusLabels = { pending:'待发送', accepted:'通道已接受', failed:'失败', cancelled:'已取消' }
const tones = { accepted:'success', failed:'error', pending:'warning', cancelled:'neutral' } as const
const failures: Record<string, string> = {
  config:'通道配置不可用。请重新检查目标和凭据。',
  timeout:'等待通道响应超时。请检查连接后再试。',
  network:'未能连接到通道。请检查目标和网络。',
  response:'通道返回了不接受此通知的响应。请检查接收方配置。',
  smtp:'SMTP 连接、TLS 或投递未被接受。请检查通道配置。',
}
const timerFormat = new Intl.DateTimeFormat('zh-CN', {dateStyle:'short', timeStyle:'short'})
const selected = ref<Name>('bark')
function blank() {
  return { enabled:false, mode:'keep' as SecretMode, url:'', token:'', device_key:'', host:'', port:465, username:'', password:'', from:'', to:'' }
}
type InputField = 'url' | 'device_key' | 'token' | 'host' | 'port' | 'username' | 'password' | 'from' | 'to'
const fields = computed<{ key:InputField; label:string; help:string; hint?:string; type?:string }[]>(() => selected.value === 'smtp' ? [
  {key:'host',label:'SMTP 主机',help:'邮件服务提供商给出的服务器主机名。',hint:'只填主机名，不含协议或路径。'},
  {key:'port',label:'端口',help:'按邮件服务给出的端口填写。',hint:'465 使用隐式 TLS，其他端口要求 STARTTLS。',type:'number'},
  {key:'from',label:'发件人邮箱',help:'邮件服务器允许发信的地址。',type:'email'},
  {key:'to',label:'收件人邮箱',help:'接收 Nexora 通知的地址。',type:'email'},
] : [{
  key:'url', label:selected.value === 'bark' ? 'Bark 推送地址' : 'Webhook 地址',
  hint:selected.value === 'bark' ? '请输入 https:// 开头的推送地址（/push）。' : '请输入 https:// 开头的地址。',
  help:selected.value === 'bark' ? '填入 Bark 服务接收推送的地址。' : '填入接收事件的 HTTPS 地址。Nexora 不跟随重定向。',
  type:'password',
}])
const secretFields = computed<{ key:InputField; label:string; help:string; type?:string }[]>(() =>
  selected.value === 'bark' ? [{key:'device_key',label:'Bark 设备密钥',help:'由 Bark 应用为目标设备生成。',type:'password'}]
    : selected.value === 'webhook' ? [{key:'token',label:'Bearer 令牌（可选）',help:'当接收端要求身份验证时填写，不含 Bearer 前缀。',type:'password'}]
      : [{key:'username',label:'SMTP 用户名',help:'需要身份验证时填写。'},
         {key:'password',label:'SMTP 密码',help:'邮件服务要求使用应用专用密码时，填写该密码。',type:'password'}])

// 每种通道各有草稿；切换通道不把未保存值写回概览。
const drafts = reactive({ bark:blank(), webhook:blank(), smtp:blank() })
const form = computed(() => drafts[selected.value])
const fieldErrors = ref<Partial<Record<InputField | 'mode', string>>>({})
const channels = ref<Channel[]>([])
const deliveries = ref<Delivery[]>([])
const error = ref('')
const message = ref('')
type Action = 'load' | 'system' | 'refresh' | `save-${Name}` | `test-${Name}` | number
const pending = ref<Action>()
const busy = computed(() => pending.value !== undefined)
const loaded = ref(false)
const systemEnabled = ref(false)
const systemDraft = ref(false)
const confirmation = ref<(Confirmation & { name:Name }) | null>(null)
const channel = computed(() => channels.value.find(item => item.name === selected.value))
const dirty = computed(() => form.value.mode !== 'keep' ||
  form.value.enabled !== Boolean(channel.value?.enabled))
const pendingTest = computed(() => deliveries.value.some(item => item.channel === selected.value && item.test && item.status === 'pending'))
const lastTest = computed(() => deliveries.value.find(item => item.channel === selected.value && item.test))
const testSummary = computed(() => lastTest.value?.status === 'accepted'
  ? labels[selected.value] + ' 已接受测试通知' : lastTest.value?.status === 'pending'
    ? '测试待发送。' : lastTest.value?.status === 'failed' ? '测试发送失败。查看最近投递了解原因。' : '')
const active = (name: Name) => channels.value.some(item => item.name === name && item.enabled)
function enterToggle(event: KeyboardEvent) {
  if (event.currentTarget instanceof HTMLInputElement && !event.currentTarget.disabled) event.currentTarget.click()
}
function syncDraft(name: Name) {
  const saved = channels.value.find(c => c.name === name)
  Object.assign(drafts[name], blank(), { enabled:!!saved?.enabled })
}
function choose(name: Name) {
  selected.value = name
  fieldErrors.value = {}
  message.value = ''
  error.value = ''
}
function shiftTab(event: KeyboardEvent) {
  const index = names.indexOf(selected.value)
  const next = event.key === 'Home' ? 0 : event.key === 'End' ? 2
    : ['ArrowRight','ArrowDown'].includes(event.key) ? (index + 1) % names.length
      : ['ArrowLeft','ArrowUp'].includes(event.key) ? (index - 1 + names.length) % names.length : -1
  if (next < 0) return
  event.preventDefault()
  choose(names[next])
  void nextTick(() => document.getElementById('notification-tab-' + names[next])?.focus())
}
function validate() {
  const result: Partial<Record<InputField | 'mode', string>> = {}
  const value = form.value
  if (value.mode === 'keep' && !channel.value) result.mode = '尚未配置发送目标和凭据，请选择替换并填写。'
  if (value.mode === 'replace' && selected.value !== 'smtp') {
    try {
      const target = new URL(value.url.trim())
      if (target.protocol !== 'https:' || target.username || target.password || target.hash) throw Error()
      if (selected.value === 'bark' && !target.pathname.endsWith('/push')) result.url = 'Bark 推送地址必须以 /push 结尾。'
    } catch { result.url = '请输入有效的 HTTPS 地址，不含用户名、密码或片段。' }
    if (selected.value === 'bark' && (!value.device_key || value.device_key.length > 256 || /\s/.test(value.device_key))) result.device_key = '请输入有效的设备密钥，不含空白。'
  }
  if (value.mode === 'replace' && selected.value === 'smtp') {
    if (!/^[a-z\d.-]+$/i.test(value.host.trim())) result.host = '请输入有效的主机名。'
    if (!Number.isInteger(value.port) || value.port < 1 || value.port > 65535) result.port = '请输入 1 到 65535 之间的整数。'
    for (const key of ['from','to'] as const) if (!/^[^\s@<>]+@[^\s@<>]+$/.test(value[key].trim())) result[key] = '请输入有效的邮箱地址。'
  }
  fieldErrors.value = result
  if (Object.keys(result).length) {
    void nextTick(() => document.querySelector<HTMLElement>('.notification-panel [aria-invalid="true"]')?.focus())
    return false
  }
  return true
}
function config(name: Name) {
  const f = drafts[name]
  return name === 'smtp'
    ? { kind:name, host:f.host.trim(), port:f.port, username:f.username, password:f.password, from:f.from.trim(), to:f.to.trim() }
    : { kind:name, url:f.url.trim(), ...(name === 'bark' ? {device_key:f.device_key} : {token:f.token || null}) }
}
// 轮询与主动刷新可能交错，只接受最新一次请求的结果。
let loadTurn = 0
async function load(initial = false) {
  const turn = ++loadTurn
  const data = await api<{channels:Channel[]; deliveries:Delivery[]; enabled:boolean}>('system/notifications')
  if (turn !== loadTurn) return
  if (initial || systemDraft.value === systemEnabled.value) systemDraft.value = data.enabled
  systemEnabled.value = data.enabled
  channels.value = data.channels
  deliveries.value = data.deliveries
  if (initial) { names.forEach(syncDraft); loaded.value = true }
}
async function run(action: Action, job: () => Promise<void>) {
  if (busy.value) return
  pending.value = action
  error.value = ''
  message.value = ''
  try { await job() }
  catch (reason) { error.value = reason instanceof Error ? reason.message : '操作失败，请重试。' }
  finally { pending.value = undefined }
}
// 只有选择替换时才发送新凭据；保留模式不填充已有凭据。
async function save(name: Name, clear = false) {
  const value = drafts[name]
  await api('system/notifications/' + name, 'PUT', {
    enabled:!clear && value.enabled,
    clear, config:!clear && value.mode === 'replace' ? config(name) : undefined,
  })
  await load()
  syncDraft(name)
  message.value = clear ? '配置已清除，通道已停用。' : '设置已保存。'
}
function submit() {
  if (!dirty.value || busy.value || !validate()) return
  const name = selected.value
  if (form.value.mode === 'clear') {
    confirmation.value = {name,title:`清除 ${labels[name]} 配置？`,detail:'发送目标与凭据将清除，通道停用，待发送的投递将取消。',action:'清除配置'}
  } else void run(`save-${name}`, () => save(name))
}
function confirmClear() {
  const prompt = confirmation.value
  confirmation.value = null
  if (prompt) void run(`save-${prompt.name}`, () => save(prompt.name, true))
}
function saveSystem() {
  if (systemDraft.value === systemEnabled.value) return
  void run('system', async () => {
    const next = systemDraft.value
    await api('system/notifications/preferences', 'PUT', {enabled:next})
    systemEnabled.value = next
    message.value = next ? '系统通知已启用。' : '系统通知已暂停，待发送通知已取消。'
    await load()
  })
}
// 测试使用已保存的通道设置，并避免同一通道重复排队测试。
function test() {
  const name = selected.value
  if (!systemEnabled.value || dirty.value || pendingTest.value || !active(name)) return
  void run(`test-${name}`, async () => {
    await api('system/notifications/' + name + '/test', 'POST')
    message.value = '测试通知已入队。'
    await load()
  })
}
function retry(item: Delivery) {
  if (!systemEnabled.value || item.status !== 'failed' || !active(item.channel)) return
  void run(item.id, async () => {
    await api('system/notifications/deliveries/' + item.id + '/retry', 'POST')
    await load()
    message.value = '已重新加入投递队列。'
  })
}
const eventLabel = (item: Delivery) => item.test ? '测试通知' : item.event === 'auth_granted' ? 'AuthDock 交互式授权成功' : 'FileDock 文件保存成功'
let refresh: number | undefined
onMounted(() => {
  void run('load', async () => {
    await load(true)
    const id = new URLSearchParams(location.search).get('delivery')
    if (id && /^\d+$/.test(id)) {
      await nextTick()
      const record = document.getElementById('notification-delivery-' + id)
      record?.focus()
      record?.querySelector('details')?.setAttribute('open', '')
    }
  })
  refresh = window.setInterval(() => { if (!busy.value && loaded.value && !document.hidden) void load().catch(() => {}) }, 3000)
})
onUnmounted(() => window.clearInterval(refresh))
</script>

<template>
  <div class="stack">
    <TaskFeedback :message="error" tone="error" />
    <TaskFeedback :message="message" tone="info" />
    <section v-if="!loaded" class="panel">
      <LoadingStatus v-if="busy">正在获取通知设置…</LoadingStatus>
      <button v-else type="button" @click="run('load', () => load(true))">重新获取通知设置</button>
    </section>
    <template v-else>
      <section class="panel">
        <h2>系统通知</h2>
        <form @submit.prevent="saveSystem">
          <SettingsRow label="允许系统发送通知" hint="关闭会取消待发送通知，不会清除通道配置。已开始发送的通知可能继续投递。">
            <template #default="{ id, describedBy }">
              <SettingSwitch :id="id" v-model="systemDraft" :disabled="pending === 'system'"
                :aria-describedby="describedBy" on-text="允许" off-text="暂停" />
            </template>
          </SettingsRow>
          <div class="actions"><TaskButton type="submit" class="primary" :pending="pending === 'system'" pending-text="正在保存…" :disabled="busy || systemDraft === systemEnabled">保存通知总开关</TaskButton></div>
        </form>
      </section>
      <div class="notification-tabs" role="tablist" aria-label="通知通道" @keydown="shiftTab">
        <button v-for="name in names" :id="'notification-tab-' + name" :key="name" type="button"
          role="tab" :aria-selected="name === selected" :aria-controls="'notification-panel-' + name"
          :tabindex="name === selected ? 0 : -1" @click="choose(name)">
          <strong>{{ labels[name] }}</strong>
          <StatusBadge :tone="active(name) ? 'success' : 'neutral'">{{ active(name) ? '已启用' : '未启用' }}</StatusBadge>
        </button>
      </div>
      <section :id="'notification-panel-' + selected" class="panel notification-panel"
        role="tabpanel" :aria-labelledby="'notification-tab-' + selected">
        <h2>{{ labels[selected] }} 配置</h2>
        <form :key="selected" novalidate @submit.prevent="submit">
          <SettingsRow label="启用通道" help="开启后，通道按已保存的配置接收所选事件。">
            <template #default="{ id }">
              <SettingSwitch :id="id" v-model="form.enabled" :disabled="pending === 'save-' + selected" on-text="启用" off-text="停用" />
            </template>
          </SettingsRow>
          <SettingsRow label="发送目标" help="目标和凭据一起加密保存，普通概览不会回显。">
            <template #default="{ id }">
              <div :id="id" class="notification-value"><StatusBadge :tone="channel ? 'success' : 'neutral'">{{ channel ? '已配置' : '未配置' }}</StatusBadge></div>
            </template>
          </SettingsRow>
          <SettingsRow label="凭据处理" :error="fieldErrors.mode">
            <template #default="{ id, describedBy, invalid }">
              <fieldset :id="id" :aria-describedby="describedBy" class="credential-options">
                <legend class="sr-only">发送目标及凭据</legend>
                <label v-for="option in [{id:'keep',label:'保留现有'},{id:'replace',label:'替换'},{id:'clear',label:'清除'}]" :key="option.id" class="check">
                  <input v-model="form.mode" type="radio" @keydown.enter.prevent="enterToggle" :value="option.id" :disabled="option.id === 'clear' && !channel"
                    :aria-invalid="option.id === 'keep' && invalid ? 'true' : undefined" @change="fieldErrors = {}" />{{ option.label }}
                </label>
                <FieldHelp label="了解替换凭据" text="保存后，新投递会使用新凭据。保留现有凭据可直接修改其他设置。" />
              </fieldset>
              <p v-if="form.mode === 'clear'" class="field-hint">清除配置后，通道将停用，待发送的投递将取消。</p>
            </template>
          </SettingsRow>
          <template v-if="form.mode === 'replace'">
            <SettingsRow v-for="field in [...fields, ...secretFields]" :key="field.key"
              :label="field.label" :help="field.help" :hint="'hint' in field ? String(field.hint || '') : undefined" :error="fieldErrors[field.key]">
              <template #default="{ id, describedBy, invalid }">
                <input :id="id" v-model="form[field.key]" :type="field.type ?? 'text'" :aria-describedby="describedBy"
                  :aria-invalid="invalid ? 'true' : undefined" :autocomplete="field.type === 'password' ? 'new-password' : 'off'"
                  @input="delete fieldErrors[field.key]" />
              </template>
            </SettingsRow>
          </template>
          <p class="field-hint">发送哪些事件，请在对应的「应用设置」中选择。</p>
          <div class="notification-save">
            <div class="actions">
              <TaskButton type="submit" class="primary" :pending="pending === 'save-' + selected" pending-text="保存中" :disabled="busy || !dirty">保存更改</TaskButton>
              <TaskButton type="button" :pending="pending === 'test-' + selected" pending-text="提交中"
                :disabled="busy || !systemEnabled || dirty || !channel?.enabled || pendingTest" @click="test">测试发送</TaskButton>
              <FieldHelp label="了解测试发送" text="使用已保存的设置发送一条测试通知。通道接受后，设备或邮箱仍可能延迟收到。" />
            </div>
            <p v-if="!systemEnabled" class="field-hint">恢复系统通知后才能测试发送。</p>
            <p v-else-if="dirty" class="field-hint">请先保存更改，再测试这组配置。</p>
            <p v-else-if="!channel?.enabled" class="field-hint">请先配置并启用此通道。</p>
            <p v-else-if="pendingTest" class="field-hint">已有测试通知待发送。</p>
            <p v-if="testSummary" class="field-hint" role="status">{{ testSummary }}</p>
          </div>
        </form>
      </section>

      <section class="panel notification-records">
        <div class="split">
          <div><h2>最近投递</h2><p class="muted">通道已接受不代表设备或邮箱已收到。</p></div>
          <TaskButton type="button" :pending="pending === 'refresh'" pending-text="刷新中" :disabled="busy" @click="run('refresh', () => load())">刷新记录</TaskButton>
        </div>
        <div v-if="deliveries.length" class="delivery-grid delivery-labels" aria-hidden="true"><span>时间</span><span>通道</span><span>事件</span><span>状态</span><span>操作</span></div>
        <DataList label="最近投递" :empty="!deliveries.length" empty-text="还没有投递记录。">
          <li v-for="item in deliveries" :id="'notification-delivery-' + item.id" :key="item.id" tabindex="-1" class="delivery-grid">
            <time v-if="item.created_at" :datetime="new Date(item.created_at * 1000).toISOString()">{{ timerFormat.format(new Date(item.created_at * 1000)) }}</time>
            <small v-else>未记录时间</small>
            <strong>{{ labels[item.channel] }}</strong>
            <span>{{ eventLabel(item) }}</span>
            <StatusBadge :tone="tones[item.status]" :pending="pending === item.id">{{ pending === item.id ? '正在重试' : statusLabels[item.status] }}</StatusBadge>
            <div class="delivery-actions actions">
              <button v-if="systemEnabled && item.status === 'failed' && active(item.channel)" type="button" :disabled="busy" @click="retry(item)">重试</button>
            </div>
            <details v-if="item.status === 'failed'" class="delivery-detail">
              <summary>查看失败原因</summary>
              <p>{{ failures[item.failure || ''] || '通道未接受该通知。检查网络和通道设置后再试。' }}</p>
              <p v-if="!item.test && item.event === 'file_saved'">文件已保存。此条通知发送失败，不影响文件。</p>
            </details>
          </li>
        </DataList>
      </section>
    </template>
  </div>
  <ConfirmDialog :request="confirmation" @confirm="confirmClear" @dismiss="confirmation = null" />
</template>
