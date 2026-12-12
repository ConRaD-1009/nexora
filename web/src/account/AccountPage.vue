<script setup lang="ts">
/** 管理当前账户的登录方式、通行密钥、会话和个人授权。 */

import { onMounted, ref } from 'vue'
import { api, ApiError, registerPasskey, supportsPasskeys } from '../api'
import ConfirmDialog, { type Confirmation } from '../ui/ConfirmDialog.vue'
import DataList from '../ui/DataList.vue'
import GrantedApps from '../authdock/GrantedApps.vue'
import PageHeader from '../ui/PageHeader.vue'
import StatusBadge from '../ui/StatusBadge.vue'
import TaskFeedback from '../ui/TaskFeedback.vue'
import { errorText, newPasswordError, type Session, type User } from './types'

const props = defineProps<{ user: User }>()
const emit = defineEmits<{ 'signed-out': [notice: string]; 'user-updated': [user: User] }>()
const password = ref({ current:'', replacement:'' })
const newPassword = ref<HTMLInputElement>()
const mfa = ref<{secret:string}>()
const code = ref('')
const recoveryCodes = ref<string[]>([])
const credentials = ref<string[]>()
const sessions = ref<Session[]>()
const busy = ref(false)
const error = ref('')
const message = ref('')
const confirm = ref<(Confirmation & { job: () => Promise<void> }) | null>(null)
const passkeys = supportsPasskeys()
const formatDate = new Intl.DateTimeFormat('zh-CN', { dateStyle:'medium', timeStyle:'short' })

async function run(job: () => Promise<void>) {
  if (busy.value) return
  busy.value = true
  error.value = ''
  message.value = ''
  try { await job() }
  catch (reason) {
    if (reason instanceof ApiError && reason.status === 401) {
      const user = await api<User>('account/me').catch(() => null)
      if (!user) emit('signed-out', '当前会话已失效，请重新登录。')
      else error.value = errorText(reason)
    } else error.value = errorText(reason)
  } finally { busy.value = false }
}

function confirmAction() {
  const job = confirm.value?.job
  confirm.value = null
  if (job) void run(job)
}

async function loadKeys() {
  credentials.value = (await api<{credentials:string[]}>('account/passkeys')).credentials
}
async function loadSessions() {
  sessions.value = await api<Session[]>('account/sessions')
}

// 修改成功后旧会话被撤销，引导用户用新密码重新登录。
async function changePassword() {
  const detail = newPasswordError(password.value.replacement)
  if (detail) {
    error.value = detail
    newPassword.value?.focus()
    return
  }
  try { await api('account/password', 'POST', password.value) }
  catch (reason) {
    if (reason instanceof ApiError && reason.status === 401 && await api<User>('account/me').catch(() => null)) {
      error.value = '当前密码不正确，请核对后再试。'
      return
    }
    throw reason
  }
  emit('signed-out', '密码已更新，所有旧会话已撤销。请用新密码登录。')
}
// 恢复码只在启用时返回，先展示给用户备份，再更新当前账户状态。
async function enableMfa() {
  if (!mfa.value) return
  try {
    recoveryCodes.value = (await api<{codes:string[]}>('account/mfa', 'PUT', { secret:mfa.value.secret, code:code.value })).codes
  } catch (reason) {
    if (reason instanceof ApiError && reason.status === 401 && await api<User>('account/me').catch(() => null)) {
      error.value = '验证器代码无效或已过期。请使用当前的 6 位验证码。'
      return
    }
    throw reason
  }
  mfa.value = undefined
  code.value = ''
  emit('user-updated', { ...props.user, mfa:true })
  await loadSessions()
}

function saveRecoveryCodes() {
  const file = new Blob([recoveryCodes.value.join('\n') + '\n'], { type:'text/plain;charset=utf-8' })
  const url = URL.createObjectURL(file)
  const link = document.createElement('a')
  link.href = url
  link.download = 'nexora-recovery-codes.txt'
  link.click()
  window.setTimeout(() => URL.revokeObjectURL(url), 1000)
}

async function addPasskey() {
  try { await registerPasskey() }
  catch (reason) {
    if (reason instanceof DOMException && ['NotAllowedError', 'AbortError'].includes(reason.name)) {
      error.value = '通行密钥注册已取消或超时，可以重试。'
      return
    }
    throw reason
  }
  await loadKeys()
  message.value = '通行密钥已添加。'
}

function askRemoveKey(key: string, index: number) {
  confirm.value = {
    title: `删除通行密钥 ${index + 1}？`, detail:'删除后，此通行密钥不能再用于登录 Nexora。',
    action:'删除通行密钥', job:async () => {
      await api('account/passkeys/' + key, 'DELETE')
      credentials.value = credentials.value?.filter(item => item !== key)
      message.value = '通行密钥已删除。'
    },
  }
}

// 单个、当前与全部会话的撤销影响不同，确认前向用户说明。
function askRevoke(session?: Session) {
  confirm.value = {
    title: session ? session.current ? '撤销当前会话？' : '撤销该会话？' : '撤销全部会话？',
    detail: session ? session.current ? '此浏览器将退出，请重新登录。' : '使用该会话的设备将被退出。' : '此浏览器和其他已登录设备都将退出。',
    action: session ? '撤销会话' : '撤销全部会话',
    job:async () => {
      if (!session) {
        await api('account/sessions/revoke', 'POST')
        emit('signed-out', '全部会话已撤销，请重新登录。')
        return
      }
      const result = await api<{revoked_current:boolean}>('account/sessions/' + session.id, 'DELETE')
      if (result.revoked_current) emit('signed-out', '当前会话已撤销，请重新登录。')
      else {
        sessions.value = sessions.value?.filter(item => item.id !== session.id)
        message.value = '该会话已撤销。'
      }
    },
  }
}

onMounted(() => void run(async () => {
  const results = await Promise.allSettled([loadKeys(), loadSessions()])
  for (const result of results) if (result.status === 'rejected') throw result.reason
}))
</script>

<template>
  <PageHeader title="个人账户" :pending="busy" description="管理登录方式、通行密钥和已登录会话。" />
  <TaskFeedback :message="error" tone="error" />
  <TaskFeedback :message="message" tone="success" />
  <div class="account-grid">
    <section class="panel stack">
      <h2>登录方式</h2>
      <p class="account-identity">当前用户名 <strong>{{ user.name }}</strong></p>
      <form @submit.prevent="run(changePassword)">
        <label>当前密码<input v-model="password.current" type="password" autocomplete="current-password" required /></label>
        <label>新密码<input ref="newPassword" v-model="password.replacement" type="password" autocomplete="new-password" aria-describedby="password-hint" required /></label>
        <p id="password-hint" class="field-hint">使用 12 到 256 字节。修改密码会撤销所有会话。</p>
        <button class="primary" :disabled="busy || !password.current || !password.replacement">修改密码</button>
      </form>
    </section>

    <section class="panel stack">
      <div class="split"><h2>二步验证与恢复码</h2><StatusBadge :tone="user.mfa ? 'success' : 'neutral'">{{ user.mfa ? '已启用' : '未启用' }}</StatusBadge></div>
      <p v-if="user.mfa && !recoveryCodes.length" class="muted">密码登录需要验证器代码或一次性恢复码。之前生成的恢复码不会再次显示。</p>
      <p v-else class="muted">启用后，密码登录还需要验证器代码或一次性恢复码。</p>
      <div v-if="!user.mfa && !mfa" class="actions"><button :disabled="busy" @click="run(async () => { mfa = await api('account/mfa', 'POST') })">设置二步验证</button></div>
      <form v-if="mfa" @submit.prevent="run(enableMfa)">
        <label>验证器密钥<input :value="mfa.secret" readonly @focus="($event.target as HTMLInputElement).select()" /></label>
        <p class="field-hint">将密钥添加到验证器应用，再输入当前的 6 位代码。启用后其他会话将被撤销。</p>
        <label>验证码<input v-model="code" inputmode="numeric" autocomplete="one-time-code" pattern="[0-9]{6}" required /></label>
        <div class="actions"><button class="primary" :disabled="busy">启用二步验证</button><button type="button" :disabled="busy" @click="mfa = undefined; code = ''">取消</button></div>
      </form>
      <div v-if="recoveryCodes.length" class="recovery-panel">
        <h3>请保存一次性恢复码</h3>
        <p>每个只能使用一次。关闭此提示或离开本页后，不再显示。</p>
        <ul><li v-for="value in recoveryCodes" :key="value"><code>{{ value }}</code></li></ul>
        <div class="actions"><button @click="saveRecoveryCodes">下载恢复码</button><button @click="recoveryCodes = []">关闭提示</button></div>
      </div>
    </section>

    <section class="panel stack">
      <div class="split"><h2>通行密钥</h2><button v-if="passkeys" :disabled="busy" @click="run(addPasskey)">添加通行密钥</button></div>
      <p v-if="!passkeys" class="muted">当前浏览器或访问地址不支持添加通行密钥。</p>
      <DataList v-if="credentials" label="已注册的通行密钥" :empty="!credentials.length" empty-text="此账户还没有通行密钥。">
        <li v-for="(key, index) in credentials" :key="key">
          <div><strong>通行密钥 {{ index + 1 }}</strong><br /><small class="data-number">标识末尾 {{ key.slice(-8) }}</small></div>
          <div class="actions"><button class="danger" :disabled="busy" :aria-label="'删除通行密钥 ' + (index + 1)" @click="askRemoveKey(key, index)">删除</button></div>
        </li>
      </DataList>
      <button v-else-if="!busy" class="plain" @click="run(loadKeys)">重新获取通行密钥</button>
    </section>

    <section class="panel stack">
      <div class="split"><h2>会话</h2><button class="danger" :disabled="busy || !sessions?.length" @click="askRevoke()">撤销全部会话</button></div>
      <p class="muted">撤销后，使用该会话的浏览器或设备需要重新登录。</p>
      <DataList v-if="sessions" label="已登录会话" :empty="!sessions.length" empty-text="没有有效会话。">
        <li v-for="(session, index) in sessions" :key="session.id">
          <div>
            <StatusBadge v-if="session.current" tone="success">当前会话</StatusBadge>
            <strong v-else>其他会话 {{ index }}</strong><br />
            <small class="data-number">到期时间 · {{ formatDate.format(new Date(session.expires_at * 1000)) }}</small>
          </div>
          <div class="actions"><button class="danger" :disabled="busy" :aria-label="session.current ? '撤销当前会话' : '撤销其他会话 ' + index" @click="askRevoke(session)">撤销</button></div>
        </li>
      </DataList>
      <button v-else-if="!busy" class="plain" @click="run(loadSessions)">重新获取会话</button>
    </section>
  </div>
  <div class="operations-section"><GrantedApps personal /></div>
  <ConfirmDialog :request="confirm" @confirm="confirmAction" @dismiss="confirm = null" />
</template>
