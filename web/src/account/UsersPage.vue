<script setup lang="ts">
/** 为管理员提供成员邀请、重置、停用和会话撤销入口。 */

import { nextTick, onMounted, ref } from 'vue'
import { api, ApiError } from '../api'
import ConfirmDialog, { type Confirmation } from '../ui/ConfirmDialog.vue'
import DataList from '../ui/DataList.vue'
import LoadingStatus from '../ui/LoadingStatus.vue'
import PageHeader from '../ui/PageHeader.vue'
import StatusBadge from '../ui/StatusBadge.vue'
import TaskFeedback from '../ui/TaskFeedback.vue'
import { errorText, type Member } from './types'

const emit = defineEmits<{ back: []; 'signed-out': [notice: string] }>()
const members = ref<Member[]>()
const denied = ref(false)
const busy = ref(false)
const name = ref('')
const inviteCode = ref<{ value: string; name: string; kind: 'invite' | 'reset' }>()
const error = ref('')
const message = ref('')
const confirm = ref<(Confirmation & { job: () => Promise<void> }) | null>(null)
const inviteInput = ref<HTMLInputElement>()

async function run(job: () => Promise<void>) {
  if (busy.value) return
  busy.value = true
  error.value = ''
  message.value = ''
  try { await job() }
  catch (reason) {
    if (reason instanceof ApiError && reason.status === 401) emit('signed-out', '当前会话已失效，请重新登录。')
    else if (reason instanceof ApiError && reason.status === 403) {
      denied.value = true
      members.value = undefined
      inviteCode.value = undefined
      await nextTick()
      document.querySelector<HTMLElement>('#main-content [data-page-title]')?.focus()
    } else error.value = errorText(reason)
  } finally { busy.value = false }
}

async function load() { members.value = await api<Member[]>('account/users') }

// 邀请返回一次性代码，保持在当前视图中，由管理员私下交付。
async function invite() {
  const label = name.value.trim()
  if (!label) {
    error.value = '请输入要邀请的用户名。'
    return
  }
  const reply = await api<{code:string}>('account/users', 'POST', { name:label })
  inviteCode.value = { value:reply.code, name:label, kind:'invite' }
  name.value = ''
  message.value = '邀请已创建，请将下方一次性邀请码交给成员。'
  await load()
}

// 停用、重置和撤销会话影响不同，确认信息对应具体账户和动作。
function ask(user: Member, action: 'reset' | 'disable' | 'revoke_sessions') {
  const label = { reset:'重置账户', disable:'停用账户', revoke_sessions:'撤销会话' }[action]
  const detail = {
    reset:'将撤销所有会话和应用授权，清除原密码、二步验证及通行密钥，并生成一次性重置码。',
    disable:'成员将无法登录。现有会话和应用授权将撤销，原密码、二步验证和通行密钥将清除。',
    revoke_sessions:'将退出该成员所有已登录设备。账户和登录方式保留，成员仍可重新登录。',
  }[action]
  confirm.value = {
    title:`${label} · ${user.name}？`, detail, action:label, job:async () => {
      const result = await api<{code?:string; revoked?:number}>('account/users/' + user.id, 'POST', { action })
      if (action === 'reset' && result.code) {
        inviteCode.value = { value:result.code, name:user.name, kind:'reset' }
        message.value = '账户已重置，旧会话已撤销。请将下方一次性重置码交给成员。'
      } else if (action === 'disable') {
        if (inviteCode.value?.name === user.name) inviteCode.value = undefined
        message.value = '账户已停用，旧会话已撤销。'
      } else if (action === 'revoke_sessions') {
        message.value = result.revoked ? `已撤销 ${user.name} 的 ${result.revoked} 个会话。` : '该成员没有有效会话。'
      }
      await load()
    },
  }
}

function confirmAction() {
  const job = confirm.value?.job
  confirm.value = null
  if (job) void run(job)
}

async function copyCode() {
  if (!inviteCode.value) return
  try {
    await navigator.clipboard.writeText(inviteCode.value.value)
    message.value = '一次性代码已复制。'
  } catch {
    inviteInput.value?.focus()
    inviteInput.value?.select()
    message.value = '无法自动复制。代码已选中，可以手动复制。'
  }
}

onMounted(() => void run(load))
</script>

<template>
  <template v-if="denied">
    <PageHeader title="无权访问" description="只有管理员可以管理此实例的用户。" />
    <section class="panel"><button class="primary" @click="emit('back')">返回工作台</button></section>
  </template>
  <template v-else>
    <PageHeader title="用户" :pending="busy && !!members" description="邀请成员、管理账户状态和撤销会话。" />
    <TaskFeedback :message="error" tone="error" />
    <TaskFeedback :message="message" tone="info" />
    <section v-if="!members" class="panel" :aria-busy="busy">
      <LoadingStatus v-if="busy">正在获取用户…</LoadingStatus>
      <button v-else class="primary" @click="run(load)">重新获取用户</button>
    </section>
    <div v-else class="stack">
      <section class="panel">
        <h2>邀请成员</h2>
        <p class="muted">邀请后，把一次性邀请码交给成员，由对方设置自己的密码。</p>
        <form class="invite-form" @submit.prevent="run(invite)">
          <label>成员用户名<input v-model="name" autocomplete="off" required /></label>
          <button class="primary" :disabled="busy || !name.trim()">生成邀请码</button>
        </form>
        <div v-if="inviteCode" class="recovery-panel">
          <label>{{ inviteCode.name }} 的{{ inviteCode.kind === 'invite' ? '邀请码' : '重置码' }}
            <input ref="inviteInput" :value="inviteCode.value" readonly @focus="($event.target as HTMLInputElement).select()" />
          </label>
          <p>代码 24 小时内有效，只能使用一次，关闭或离开后不再显示。</p>
          <div class="actions"><button @click="copyCode">复制一次性代码</button><button @click="inviteCode = undefined">关闭</button></div>
        </div>
      </section>
      <section class="panel">
        <h2>账户列表</h2>
        <DataList label="账户列表" :empty="!members.length" empty-text="没有可显示的账户。">
          <li v-for="member in members" :key="member.id">
            <div class="member-label"><strong>{{ member.name }}</strong><small>{{ member.role === 'admin' ? '管理员' : '成员' }}</small></div>
            <StatusBadge :tone="!member.active ? 'neutral' : member.has_password ? 'success' : 'warning'">
              {{ !member.active ? '已停用' : member.has_password ? '已启用' : '待设置密码' }}
            </StatusBadge>
            <div v-if="member.role === 'member'" class="actions">
              <button v-if="member.active && member.has_password" :disabled="busy" @click="ask(member, 'revoke_sessions')">撤销会话</button>
              <button :disabled="busy" @click="ask(member, 'reset')">重置账户</button>
              <button v-if="member.active" class="danger" :disabled="busy" @click="ask(member, 'disable')">停用账户</button>
            </div>
          </li>
        </DataList>
      </section>
    </div>
  </template>
  <ConfirmDialog :request="confirm" @confirm="confirmAction" @dismiss="confirm = null" />
</template>
