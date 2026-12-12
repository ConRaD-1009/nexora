<script setup lang="ts">
/** 管理 OIDC 客户端、回调与授权，区分服务器配置和尚未保存的表单。 */

import { computed, nextTick, onMounted, ref } from 'vue'
import { api } from '../api'
import CollectionPanel from '../ui/CollectionPanel.vue'
import ConfirmDialog, { type Confirmation } from '../ui/ConfirmDialog.vue'
import DataList from '../ui/DataList.vue'
import LoadingStatus from '../ui/LoadingStatus.vue'
import PageHeader from '../ui/PageHeader.vue'
import SettingsRow from '../ui/SettingsRow.vue'
import SettingSwitch from '../ui/SettingSwitch.vue'
import StatusBadge from '../ui/StatusBadge.vue'
import TaskButton from '../ui/TaskButton.vue'
import TaskFeedback from '../ui/TaskFeedback.vue'
import UiIcon from '../ui/UiIcon.vue'

type Client = { id:string; name:string; enabled:boolean; confidential:boolean; redirect_uris:string[] }
type Grant = { id:number; account:string; scope:string; granted_at:number|null }
type Detail = Client & { grants:Grant[] }
type Metadata = { issuer:string; authorization_endpoint:string; token_endpoint:string; userinfo_endpoint:string; jwks_uri:string }
type Reply = { clients:Client[]; metadata:Metadata|null }
const response = ref<Reply>()
const query = ref('')
const clients = computed(() => {
  const term = query.value.trim().toLowerCase()
  return response.value?.clients.filter(client => client.name.toLowerCase().includes(term) || client.id.toLowerCase().includes(term)) ?? []
})
const showEndpoints = ref(false)
const registerButton = ref<HTMLButtonElement>()
const nameInput = ref<HTMLInputElement>()
const nameError = ref('')
const detail = ref<Detail>()
const selected = ref('')
const edit = ref(false)
const creating = ref(false)
const name = ref('')
const confidential = ref(true)
const redirects = ref([''])
const rowErrors = ref<Record<number, string>>({})
const alert = ref('')
const feedback = ref('')
const copyHint = ref('')
const busy = ref(false)
const secret = ref('')
const secretTitle = ref('')
const confirm = ref<(Confirmation & { run:() => Promise<void> }) | null>(null)
const title = ref<HTMLElement>()
const metadata = computed(() => response.value?.metadata)
const registeredHost = computed(() => detail.value ? new URL(detail.value.redirect_uris[0]).hostname : '')
const timing = new Intl.DateTimeFormat('zh-CN', { dateStyle:'short', timeStyle:'short' })
const endpoints = computed(() => metadata.value ? [
  {name:'发现文档', url:metadata.value.issuer+'/.well-known/openid-configuration'},
  {name:'JWKS', url:metadata.value.jwks_uri},
  {name:'授权端点',url:metadata.value.authorization_endpoint},
  {name:'令牌端点',url:metadata.value.token_endpoint},
  {name:'用户信息端点',url:metadata.value.userinfo_endpoint},
] : [])

async function load() { response.value = await api<Reply>('authdock/clients') }
// 读取选定客户端的最新详情，并用回调列表的副本初始化编辑草稿。
async function loadDetail(id: string) {
  detail.value = await api<Detail>('authdock/clients/' + id)
  selected.value = id
  redirects.value = [...detail.value.redirect_uris]
}
async function run(job: () => Promise<void>) {
  if (busy.value) return
  busy.value = true
  alert.value = ''
  feedback.value = copyHint.value = ''
  try { await job() }
  catch (issue) { alert.value = issue instanceof Error ? issue.message : '操作失败。' }
  finally { busy.value = false }
}
function open(id: string) {
  secret.value = ''
  edit.value = false
  rowErrors.value = {}
  creating.value = false
  void run(async () => {
    await loadDetail(id)
    showEndpoints.value = false
    await nextTick()
    title.value?.focus()
  })
}
function back() {
  const id = selected.value
  selected.value = ''
  detail.value = undefined
  creating.value = false
  edit.value = false
  secret.value = ''
  feedback.value = copyHint.value = alert.value = ''
  showEndpoints.value = false
  void nextTick(() => (document.getElementById('client-' + id) ?? registerButton.value)?.focus())
}
function start() {
  feedback.value = copyHint.value = alert.value = secret.value = nameError.value = ''
  creating.value = true
  name.value = ''
  confidential.value = true
  redirects.value = ['']
  rowErrors.value = {}
  void nextTick(() => nameInput.value?.focus())
}
function editCallbacks() {
  feedback.value = copyHint.value = alert.value = ''
  edit.value = true
  rowErrors.value = {}
  void nextTick(() => document.querySelector<HTMLInputElement>('.authdock-form input')?.focus())
}
function removeRow(i: number) {
  redirects.value.splice(i, 1)
  rowErrors.value = {}
}
function validate() {
  const errors: Record<number, string> = {}
  const prior = new Set()
  let host = registeredHost.value
  redirects.value.forEach((value, i) => {
    try {
      const url = new URL(value)
      const local = url.hostname === 'localhost' || url.hostname === '[::1]' || /^127\.\d+\.\d+\.\d+$/.test(url.hostname)
      if (value.length > 2048 || /[^!-~]|\\/.test(value) || !(value.startsWith('https://') || value.startsWith('http://') && local)
        || url.username || url.password || value.includes('#')
        || ['code','state','iss','error','error_description','error_uri'].some(key => url.searchParams.has(key))) throw new Error()
      host ||= url.hostname
      if (url.hostname !== host) errors[i] = '请使用相同的主机名「' + host + '」。'
      if (prior.has(value)) errors[i] = '此回调地址已填写。'
      prior.add(value)
    } catch { errors[i] = '请输入有效的 HTTPS 地址或本机回环地址，不含凭据、片段或协议保留参数。' }
  })
  rowErrors.value = errors
  if (Object.keys(errors).length) {
    void nextTick(() => document.querySelector<HTMLElement>('.authdock-form [aria-invalid="true"]')?.focus())
    return false
  }
  return true
}
// 保存既有客户端的回调和创建客户端分别调用独立接口。
function submit() {
  if (busy.value) return
  if (creating.value && (!name.value.trim() || new TextEncoder().encode(name.value.trim()).length > 160)) {
    nameError.value = '请填写应用名称，长度不能超过 160 字节。'
    void nextTick(() => nameInput.value?.focus())
    return
  }
  if (!validate()) return
  if (creating.value) {
    void run(async () => {
      const added = await api<{client_id:string;client_secret:string|null}>('authdock/clients', 'POST', { name:name.value, confidential:confidential.value, redirect_uris:redirects.value })
      secret.value = added.client_secret ?? ''
      secretTitle.value = '请保存新应用的客户端密钥'
      creating.value = false
      query.value = ''
      showEndpoints.value = false
      await loadDetail(added.client_id)
      await load()
      feedback.value = '应用已注册。'
      await nextTick()
      title.value?.focus()
    })
  } else if (detail.value) {
    const id = detail.value.id
    confirm.value = {
      title:`保存「${detail.value.name}」的新回调地址？`, detail:'此应用的待确认请求、未使用授权码和现有访问令牌将失效。用户需要从应用重新发起登录。',
      action:'保存回调地址', run:async () => {
        await api('authdock/clients/'+id,'PATCH',{redirect_uris:redirects.value})
        edit.value = false
        await loadDetail(id)
        await load()
        feedback.value = '回调地址已更新。'
      },
    }
  }
}
function toggle() {
  const client = detail.value
  if (!client) return
  const update = async () => {
    await api('authdock/clients/'+client.id, 'POST', {enabled:!client.enabled})
    await loadDetail(client.id)
    await load()
    feedback.value = client.enabled ? '应用已停用。' : '应用已启用。'
  }
  if (!client.enabled) { void run(update); return }
  confirm.value = {
    title:`停用「${client.name}」？`, detail:'应用将不能新发起登录，并撤销所有既有授权、待授权请求、授权码与访问令牌。',
    action:'停用应用', run:update,
  }
}
// 轮换后只展示这一次生成的密钥，离开详情时清除展示状态。
function rotate() {
  const client = detail.value
  if (!client) return
  confirm.value = {
    title:`轮换「${client.name}」的客户端密钥？`, detail:'旧密钥、待授权请求、未使用的授权码和现有访问令牌会立即失效。请在外部应用更新密钥后再登录。',
    action:'轮换客户端密钥',
    run:async () => {
      secret.value = (await api<{client_secret:string}>('authdock/clients/'+client.id+'/rotate','POST')).client_secret
      secretTitle.value = '请用新密钥更新外部应用'
      feedback.value = '已轮换客户端密钥。'
    },
  }
}
function revoke(grant: Grant) {
  const id = selected.value
  confirm.value = {
    title:`撤销「${grant.account}」的授权？`, detail:'此用户对该应用的未使用授权码和访问令牌将失效。再次登录需重新授权。',
    action:'撤销授权', run:async () => {
      await api('authdock/clients/'+id+'/grants/'+grant.id,'DELETE')
      await loadDetail(id)
      feedback.value = '授权已撤销。'
    },
  }
}
function applyConfirmed() {
  const doIt = confirm.value?.run
  confirm.value = null
  if (doIt) void run(doIt)
}
async function copy(value: string, event: Event) {
  const button = event.currentTarget as HTMLElement | null
  copyHint.value = feedback.value = ''
  try { await navigator.clipboard.writeText(value); feedback.value = '已复制。' }
  catch {
    const control = button?.parentElement?.querySelector<HTMLElement>('input, code')
    control?.focus()
    if (control instanceof HTMLInputElement) control.select()
    else if (control) window.getSelection()?.selectAllChildren(control)
    copyHint.value = '无法自动复制，请手动复制。'
  }
}
onMounted(() => void run(load))
</script>

<template>
  <PageHeader title="AuthDock 应用接入" :pending="busy && !!response" description="通过 OpenID Connect 接入应用，管理登录配置和用户授权。">
    <template v-if="metadata" #action>
      <button v-if="creating || detail" type="button" :disabled="busy" @click="back"><UiIcon name="back" />返回应用列表</button>
      <button v-else ref="registerButton" type="button" class="primary" :disabled="busy" @click="start"><UiIcon name="plus" />注册应用</button>
    </template>
  </PageHeader>
  <div class="stack authdock">
    <TaskFeedback :message="alert" tone="error" />
    <TaskFeedback :message="copyHint || feedback" :tone="copyHint ? 'info' : 'success'" />
    <section v-if="!response" class="panel">
      <LoadingStatus v-if="busy">正在获取 AuthDock 状态…</LoadingStatus>
      <button v-else type="button" @click="run(load)">重新获取状态</button>
    </section>
    <section v-else-if="!metadata" class="panel">
      <h2 class="icon-heading"><UiIcon name="shield" />HTTPS 尚未配置</h2>
      <p>请在 HTTPS 反向代理后运行 Nexora，并在主机上设置固定的 NEXORA_ORIGIN。AuthDock 使用该地址作为 Issuer。</p>
    </section>
    <template v-else>
      <section v-if="secret" class="panel authdock-secret">
        <h2 class="icon-heading"><UiIcon name="key" />{{ secretTitle }}</h2>
        <p>密钥仅显示这一次。请先将它保存到外部应用的安全存储中。</p>
        <div class="actions">
          <input aria-label="新客户端密钥" :value="secret" readonly />
          <button type="button" @click="copy(secret, $event)"><UiIcon name="copy" />复制新密钥</button>
          <button type="button" @click="secret = ''">关闭提示</button>
        </div>
      </section>
      <section v-if="detail" class="panel client-overview">
        <div class="card-heading">
          <span class="card-symbol"><UiIcon name="apps" /></span>
          <div class="collection-name">
            <h2 ref="title" tabindex="-1">{{ detail.name }}</h2>
            <small>{{ detail.confidential ? '机密客户端 · HTTP Basic 或表单验证' : '公开客户端 · 无需客户端密钥' }}</small>
          </div>
          <StatusBadge :tone="detail.enabled ? 'success' : 'neutral'">{{ detail.enabled ? '已启用' : '已停用' }}</StatusBadge>
        </div>
        <div class="copy-line">
          <span>Client ID</span>
          <code tabindex="-1">{{ detail.id }}</code>
          <button type="button" class="icon-button" aria-label="复制 Client ID" title="复制 Client ID" @click="copy(detail.id, $event)"><UiIcon name="copy" /></button>
        </div>
      </section>

      <section v-if="!creating" class="panel provider">
        <div class="provider-heading">
          <span class="card-symbol"><UiIcon name="shield" /></span>
          <div class="provider-name">
            <div class="actions">
              <h2>OpenID Connect</h2>
              <StatusBadge :tone="metadata.issuer.startsWith('https:') ? 'success' : 'info'">{{ metadata.issuer.startsWith('https:') ? '固定 HTTPS Issuer' : '本机开发' }}</StatusBadge>
            </div>
            <small>授权码模式 · PKCE S256</small>
          </div>
          <div class="copy-line">
            <span>Issuer</span>
            <code tabindex="-1">{{ metadata.issuer }}</code>
            <button type="button" class="icon-button" aria-label="复制 Issuer" title="复制 Issuer" @click="copy(metadata.issuer, $event)"><UiIcon name="copy" /></button>
          </div>
          <button type="button" class="plain endpoint-toggle" :aria-expanded="showEndpoints" aria-controls="auth-endpoints" @click="showEndpoints = !showEndpoints">
            接入端点<UiIcon name="down" />
          </button>
        </div>
        <div v-show="showEndpoints" id="auth-endpoints" class="endpoint-list">
          <div v-for="item in endpoints" :key="item.name" class="copy-line">
            <span>{{ item.name }}</span>
            <code tabindex="-1">{{ item.url }}</code>
            <button type="button" class="icon-button" :aria-label="'复制' + item.name" :title="'复制' + item.name" @click="copy(item.url, $event)"><UiIcon name="copy" /></button>
          </div>
        </div>
      </section>

      <CollectionPanel v-if="!creating && !detail" v-model="query" kind="apps" label="已接入应用" search="搜索应用名称或 Client ID"
        :count="clients.length" :total="response.clients.length" empty-text="还没有接入应用。">
        <template #empty-action><small>选择「注册应用」，填写应用名称和回调地址即可开始接入。</small></template>
        <template #columns>
          <div class="client-columns collection-labels" aria-hidden="true">
            <span>应用名称</span><span>客户端类型</span><span>回调地址</span><span>状态</span>
          </div>
        </template>
        <li v-for="client in clients" :key="client.id" class="client-row">
          <button :id="'client-' + client.id" type="button" class="client-columns" :disabled="busy" @click="open(client.id)">
            <span class="client-name">
              <span class="card-symbol"><UiIcon name="apps" /></span>
              <span class="collection-name">
                <strong>{{ client.name }}</strong>
                <small class="client-id" :title="client.id">Client ID · {{ client.id.slice(0, 10) }}…{{ client.id.slice(-6) }}</small>
              </span>
            </span>
            <span class="client-type">{{ client.confidential ? '机密客户端' : '公开客户端' }}</span>
            <span class="client-count data-number">{{ client.redirect_uris.length }} 个<span class="callback-label">回调地址</span></span>
            <StatusBadge :tone="client.enabled ? 'success' : 'neutral'">{{ client.enabled ? '已启用' : '已停用' }}</StatusBadge>
            <UiIcon name="chevron" />
          </button>
        </li>
      </CollectionPanel>

      <section v-if="creating || detail" class="panel authdock-callbacks">
        <div class="split">
          <h2 class="icon-heading"><UiIcon :name="creating ? 'apps' : 'link'" />{{ creating ? '注册应用' : '回调地址' }}</h2>
          <button v-if="detail && !edit" type="button" :disabled="busy" @click="editCallbacks">编辑回调地址</button>
        </div>
        <form v-if="creating || edit" class="authdock-form" @submit.prevent="submit">
          <SettingsRow v-if="creating" label="应用名称" hint="用户确认授权时会看到此名称，最长 160 字节。" :error="nameError">
            <template #default="{ id, describedBy, invalid }">
              <input :id="id" ref="nameInput" v-model="name" :aria-invalid="invalid" :aria-describedby="describedBy" required @input="nameError = ''" />
            </template>
          </SettingsRow>
          <SettingsRow v-if="creating" label="机密客户端" hint="服务端应用可使用密钥。浏览器或本机应用通常选择公开客户端。">
            <template #default="{id, describedBy}">
              <SettingSwitch :id="id" v-model="confidential" :aria-describedby="describedBy" :disabled="busy" on-text="需要客户端密钥" off-text="无需客户端密钥" />
            </template>
          </SettingsRow>
          <div class="callback-rule">
            <h3 v-if="creating">回调地址</h3>
            <p class="muted">填写 1 至 16 个 HTTPS 地址，本机回环可用 HTTP。{{ registeredHost ? '主机名须为 ' + registeredHost + '。' : '所有地址须使用同一主机名。' }}</p>
          </div>
          <SettingsRow v-for="(_, i) in redirects" :key="i" :label="'回调地址 ' + (i+1)"
            :hint="i === 0 ? '必须与应用发起登录时使用的回调地址完全一致。' : undefined" :error="rowErrors[i]">
            <template #default="{ id, describedBy, invalid }">
              <div class="actions">
                <input :id="id" v-model="redirects[i]" :aria-describedby="describedBy" :aria-invalid="invalid ? 'true' : undefined"
                  autocomplete="off" inputmode="url" required @input="delete rowErrors[i]" />
                <button v-if="redirects.length > 1" type="button" :disabled="busy" :aria-label="'移除回调地址 ' + (i+1)" @click="removeRow(i)">移除</button>
              </div>
            </template>
          </SettingsRow>
          <div class="split">
            <button type="button" class="plain" :disabled="busy || redirects.length >= 16" @click="redirects.push('')"><UiIcon name="plus" />添加回调地址</button>
            <div class="actions">
              <button v-if="edit" type="button" :disabled="busy" @click="edit = false; redirects = detail?.redirect_uris.slice() ?? []">取消</button>
              <TaskButton type="submit" class="primary" :pending="busy" :pending-text="creating ? '正在注册' : '正在保存'"
                :disabled="!creating && JSON.stringify(redirects) === JSON.stringify(detail?.redirect_uris)">{{ creating ? '注册应用' : '保存回调地址' }}</TaskButton>
            </div>
          </div>
        </form>
        <ul v-else-if="detail" class="callback-list">
          <li v-for="uri in detail.redirect_uris" :key="uri">{{ uri }}</li>
        </ul>
      </section>

      <template v-if="detail">
        <section class="panel">
          <h2 class="icon-heading"><UiIcon name="user" />已有授权<span class="collection-count">{{ detail.grants.length }} 项</span></h2>
          <DataList label="已有授权" :empty="!detail.grants.length" empty-text="尚无用户授权此应用。">
            <li v-for="grant in detail.grants" :key="grant.id">
              <div class="collection-name"><strong>{{ grant.account }}</strong><small>{{ grant.scope.includes('profile') ? '账号标识、显示名称' : '账号标识' }}</small></div>
              <time v-if="grant.granted_at !== null" :datetime="new Date(grant.granted_at*1000).toISOString()">{{ timing.format(new Date(grant.granted_at*1000)) }}</time><small v-else>未记录时间</small>
              <div class="actions"><button class="danger" type="button" :disabled="busy || edit" @click="revoke(grant)">撤销授权</button></div>
            </li>
          </DataList>
        </section>
        <section class="panel split authdock-commands">
          <div>
            <h2>应用管理</h2>
            <p class="field-hint">{{ detail.enabled ? '停用应用将撤销已有授权，并使当前访问令牌失效。' : '启用后，用户可以从该应用重新发起登录。' }}</p>
          </div>
          <div class="actions">
            <button v-if="detail.confidential" type="button" :disabled="busy || edit" @click="rotate"><UiIcon name="key" />轮换客户端密钥</button>
            <button type="button" :class="{danger:detail.enabled}" :disabled="busy || edit" @click="toggle">{{ detail.enabled ? '停用应用' : '启用应用' }}</button>
          </div>
        </section>
      </template>
    </template>
  </div>
  <ConfirmDialog :request="confirm" @confirm="applyConfirmed" @dismiss="confirm = null" />
</template>
