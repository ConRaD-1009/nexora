<script setup lang="ts">
/** 管理 OIDC 客户端、回调与授权，区分服务器配置和尚未保存的表单。 */

import { computed, nextTick, onMounted, ref } from 'vue'
import { api } from '../api'
import ConfirmDialog, { type Confirmation } from '../ui/ConfirmDialog.vue'
import DataList from '../ui/DataList.vue'
import PageHeader from '../ui/PageHeader.vue'
import SettingsRow from '../ui/SettingsRow.vue'
import StatusBadge from '../ui/StatusBadge.vue'
import TaskFeedback from '../ui/TaskFeedback.vue'

type Client = { id:string; name:string; enabled:boolean; confidential:boolean }
type Grant = { id:number; account:string; scope:string; granted_at:number|null }
type Detail = Client & { redirect_uris:string[]; grants:Grant[] }
type Metadata = { issuer:string; authorization_endpoint:string; token_endpoint:string; userinfo_endpoint:string; jwks_uri:string }
type Reply = { clients:Client[]; metadata:Metadata|null }
const response = ref<Reply>()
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
const busy = ref(false)
const secret = ref('')
const secretTitle = ref('')
const confirm = ref<(Confirmation & { run:() => Promise<void> }) | null>(null)
const title = ref<HTMLElement>()
const metadata = computed(() => response.value?.metadata)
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
  feedback.value = ''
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
    await nextTick()
    title.value?.focus()
  })
}
function back() {
  selected.value = ''
  detail.value = undefined
  creating.value = false
  edit.value = false
  secret.value = ''
}
function start() {
  back()
  creating.value = true
  name.value = ''
  confidential.value = true
  redirects.value = ['']
  rowErrors.value = {}
}
function removeRow(i: number) {
  redirects.value.splice(i, 1)
  rowErrors.value = {}
}
function validate() {
  const errors: Record<number, string> = {}
  const prior = new Set()
  redirects.value.forEach((value, i) => {
    try {
      const url = new URL(value)
      if (value.length > 2048 || value !== value.trim() || !(url.protocol === 'https:' || url.protocol === 'http:' && ['localhost','127.0.0.1','[::1]'].includes(url.hostname)) || url.username || url.password || url.hash
        || ['code','state','iss','error','error_description'].some(key => url.searchParams.has(key))) throw new Error()
      if (prior.has(value)) errors[i] = '此回调地址已填写。'
      prior.add(value)
    } catch { errors[i] = '请输入HTTPS 地址或受支持的本机回调，不含凭据、片段或协议保留参数。' }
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
  if (!validate()) return
  if (creating.value) {
    if (!name.value.trim()) {alert.value = '请填写应用名称。'; return}
    void run(async () => {
      const added = await api<{client_id:string;client_secret:string|null}>('authdock/clients', 'POST', { name:name.value, confidential:confidential.value, redirect_uris:redirects.value })
      secret.value = added.client_secret ?? ''
      secretTitle.value = '请保存新应用的客户端密钥'
      creating.value = false
      await loadDetail(added.client_id)
      await load()
      feedback.value = '应用已注册。'
    })
  } else if (selected.value) {
    const id = selected.value
    confirm.value = {
      title:'保存新的回调地址？', detail:'此应用的待确认请求、未使用授权码和现有访问令牌将失效。用户需要从应用重新发起登录。',
      action:'保存回调地址', run:async () => {
        await api('authdock/clients/'+id,'PATCH',{redirect_uris:redirects.value})
        edit.value = false
        await loadDetail(id)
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
  try { await navigator.clipboard.writeText(value); feedback.value = '已复制。' }
  catch {
    const control = button?.parentElement?.querySelector<HTMLInputElement>('input')
    control?.focus()
    control?.select()
    feedback.value = '无法自动复制，请手动复制。'
  }
}
onMounted(() => void run(load))
</script>

<template>
  <PageHeader title="AuthDock 应用接入" description="登记外部应用，管理客户端凭据以及用户授权。">
    <template v-if="metadata && !creating && !detail" #action><button type="button" class="primary" :disabled="busy" @click="start">注册应用</button></template>
  </PageHeader>
  <div class="stack">
    <TaskFeedback :message="alert" tone="error" />
    <TaskFeedback :message="feedback" tone="info" />
    <section v-if="!response" class="panel">
      <p v-if="busy" role="status">正在获取 AuthDock 状态…</p>
      <button v-else type="button" @click="run(load)">重新获取状态</button>
    </section>
    <section v-else-if="!metadata" class="panel">
      <h2>HTTPS 尚未配置</h2>
      <p>请在 HTTPS 反向代理后运行 Nexora，并在主机上设置固定的 NEXORA_ORIGIN。AuthDock 使用该地址作为 Issuer。</p>
    </section>
    <template v-else>
      <section v-if="secret" class="panel authdock-secret">
        <h2>{{ secretTitle }}</h2><p>只在此次操作后显示。先保存到外部应用的安全凭据存储，再关闭此提示。</p>
        <label>新客户端密钥</label>
        <div class="actions"><input aria-label="新客户端密钥" :value="secret" readonly /><button type="button" @click="copy(secret, $event)">复制新密钥</button><button type="button" @click="secret = ''">关闭提示</button></div>
      </section>
      <section v-if="!creating && !detail" class="panel">
        <h2>已接入应用</h2>
        <DataList label="已接入应用" :empty="!response.clients.length" empty-text="还没有接入应用。可以注册第一个应用。">
          <li v-for="client in response.clients" :key="client.id">
            <button type="button" class="plain" :disabled="busy" @click="open(client.id)">{{ client.name }}</button>
            <StatusBadge :tone="client.enabled ? 'success' : 'neutral'">{{ client.enabled ? '已启用' : '已停用' }}</StatusBadge>
          </li>
        </DataList>
      </section>

      <section v-if="creating || detail" class="panel">
        <div class="split">
          <h2 ref="title" tabindex="-1">{{ creating ? '注册应用' : detail?.name }}</h2>
          <button type="button" :disabled="busy" @click="back">返回应用列表</button>
        </div>
        <template v-if="detail">
          <SettingsRow label="应用状态"><StatusBadge :tone="detail.enabled ? 'success' : 'neutral'">{{ detail.enabled ? '已启用' : '已停用' }}</StatusBadge></SettingsRow>
          <SettingsRow label="Client ID"><template #default="{id}"><div class="actions"><input :id="id" :value="detail.id" readonly class="data-number" /><button type="button" @click="copy(detail.id, $event)">复制 Client ID</button></div></template></SettingsRow>
          <SettingsRow :label="metadata.issuer.startsWith('https:') ? '固定 HTTPS Issuer' : '本机开发 Issuer'"><template #default="{id}"><div class="actions"><input :id="id" :value="metadata.issuer" readonly /><button type="button" @click="copy(metadata.issuer, $event)">复制 Issuer</button></div></template></SettingsRow>
          <div class="actions authdock-commands">
            <button v-if="detail.confidential" type="button" :disabled="busy" @click="rotate">轮换客户端密钥</button>
            <button type="button" :class="{danger:detail.enabled}" :disabled="busy" @click="toggle">{{ detail.enabled ? '停用应用' : '启用应用' }}</button>
          </div>
          <div v-if="!edit" class="authdock-callbacks">
            <div class="split"><h3>回调地址</h3><button type="button" @click="edit = true">编辑回调地址</button></div>
            <ol><li v-for="uri in detail.redirect_uris" :key="uri">{{ uri }}</li></ol>
          </div>
        </template>
        <form v-if="creating || edit" class="authdock-form" @submit.prevent="submit">
          <SettingsRow v-if="creating" label="应用名称"><template #default="{id}"><input :id="id" v-model="name" required /></template></SettingsRow>
          <SettingsRow v-if="creating" label="机密客户端" help="由服务端应用保存密钥。纯浏览器或本机应用可使用公开客户端。">
            <template #default="{id}"><label class="check"><input :id="id" v-model="confidential" type="checkbox" /> 需要客户端密钥</label></template>
          </SettingsRow>
          <SettingsRow v-for="(_, i) in redirects" :key="i" :label="'回调地址 ' + (i+1)"
            :hint="i === 0 ? '必须与应用发起登录时使用的回调地址完全一致。' : undefined" :error="rowErrors[i]">
            <template #default="{ id, describedBy, invalid }">
              <div class="actions">
                <input :id="id" v-model="redirects[i]" :aria-describedby="describedBy" :aria-invalid="invalid ? 'true' : undefined"
                  autocomplete="off" inputmode="url" required @input="delete rowErrors[i]" />
                <button v-if="redirects.length > 1" type="button" :aria-label="'移除回调地址 ' + (i+1)" @click="removeRow(i)">移除</button>
              </div>
            </template>
          </SettingsRow>
          <div class="actions">
            <button type="button" :disabled="redirects.length >= 16" @click="redirects.push('')">添加回调地址</button>
            <button type="submit" class="primary" :disabled="busy || (!creating && JSON.stringify(redirects) === JSON.stringify(detail?.redirect_uris))">{{ creating ? '注册应用' : '保存回调地址' }}</button>
            <button v-if="edit" type="button" @click="edit = false; redirects = detail?.redirect_uris.slice() ?? []">取消</button>
          </div>
        </form>
      </section>
      <template v-if="detail">
        <section class="panel">
          <h2>协议接入</h2><p>OpenID Connect 授权码 + PKCE S256，机密客户端可使用 HTTP Basic 或表单验证，公开客户端不使用密钥。</p>
          <SettingsRow v-for="item in endpoints" :key="item.name" :label="item.name">
            <template #default="{id}"><div class="actions"><input :id="id" :value="item.url" readonly /><button type="button" @click="copy(item.url, $event)">复制{{ item.name }}</button></div></template>
          </SettingsRow>
        </section>
        <section class="panel">
          <h2>已有授权</h2>
          <DataList label="已有授权" :empty="!detail.grants.length" empty-text="尚无用户授权此应用。">
            <li v-for="grant in detail.grants" :key="grant.id">
              <strong>{{ grant.account }}</strong><small>{{ grant.scope.includes('profile') ? '账号标识、显示名称' : '账号标识' }}</small>
              <time v-if="grant.granted_at !== null" :datetime="new Date(grant.granted_at*1000).toISOString()">{{ timing.format(new Date(grant.granted_at*1000)) }}</time><small v-else>未记录时间</small>
              <div class="actions"><button class="danger" type="button" @click="revoke(grant)">撤销授权</button></div>
            </li>
          </DataList>
        </section>
      </template>
    </template>
  </div>
  <ConfirmDialog :request="confirm" @confirm="applyConfirmed" @dismiss="confirm = null" />
</template>
