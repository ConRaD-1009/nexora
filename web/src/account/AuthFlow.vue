<script setup lang="ts">
/** 串联首装、成员激活、密码登录、二步验证和通行密钥登录步骤。 */

import { computed, nextTick, ref, watch } from 'vue'
import { api, ApiError, loginPasskey, supportsPasskeys } from '../api'
import PageHeader from '../ui/PageHeader.vue'
import TaskButton from '../ui/TaskButton.vue'
import TaskFeedback from '../ui/TaskFeedback.vue'
import UiIcon from '../ui/UiIcon.vue'
import { errorText, newPasswordError, type User } from './types'

type Step = 'verify' | 'create' | 'login' | 'mfa' | 'enroll'
type SetupReply = { status: 'valid' | 'expired' | 'invalid' | 'complete' }
const props = defineProps<{ setup: boolean; notice?: string }>()
const emit = defineEmits<{ authenticated: [user: User]; 'setup-complete': [] }>()
const step = ref<Step>(props.setup ? 'verify' : 'login')
const recovery = ref(false)
const pending = ref<Step | 'passkey'>()
const busy = computed(() => !!pending.value)
const name = ref('')
const password = ref('')
const code = ref('')
const verified = ref('')
const message = ref('')
const error = ref('')
const stepCard = ref<HTMLElement>()
const nameInput = ref<HTMLInputElement>()
const passInput = ref<HTMLInputElement>()
const codeInput = ref<HTMLInputElement>()
const passkeys = supportsPasskeys()
const titles = { verify:'验证首装码', create:'创建首位管理员', login:'登录工作台', mfa:'二步验证', enroll:'设置账户密码' }
const descriptions = computed(() => {
  if (step.value === 'mfa') return recovery.value
    ? '输入此前保存的一次性恢复码。使用后，此码将失效。' : '打开验证器应用，输入 Nexora 当前的 6 位验证码。'
  return {
    verify:'从服务数据目录的 setup-code 文件取得一次性首装码。',
    create:'为此实例设置首位管理员。创建后将直接进入工作台。',
    login:'使用你的 Nexora 账户登录此实例。',
    enroll:'使用管理员提供的邀请或重置码设置密码。',
  }[step.value]
})

async function focusTitle() {
  await nextTick()
  stepCard.value?.querySelector<HTMLElement>('[data-page-title]')?.focus()
}

// 步骤切换后清理当前错误及不再适用的校验状态，并移动标题焦点。
function go(target: Step) {
  step.value = target
  error.value = ''
  message.value = ''
  code.value = ''
  recovery.value = false
  if (target !== 'mfa') password.value = ''
  if (target !== 'create') verified.value = ''
  void focusTitle()
}

watch(() => props.setup, (required) => {
  if (!required && (step.value === 'verify' || step.value === 'create')) go('login')
})

async function run(action: () => Promise<void>) {
  if (busy.value) return
  pending.value = action === signInWithPasskey ? 'passkey' : step.value
  error.value = ''
  message.value = ''
  try { await action() }
  catch (reason) { error.value = errorText(reason) }
  finally { pending.value = undefined }
}

function completed() {
  go('login')
  emit('setup-complete')
  message.value = '首装已完成，旧首装码不能再次使用。请用管理员账户登录。'
}

async function setupStatus(value: string) {
  return (await api<SetupReply>('account/setup/verify', 'POST', { code: value })).status
}

// 首装码不可用时停留在校验流程，不继续显示创建管理员表单。
async function requireNewCode(status: 'expired' | 'invalid') {
  go('verify')
  error.value = status === 'expired'
    ? '首装码已过期。请重启 Nexora 服务，再使用数据目录中生成的新首装码。'
    : '首装码无效。请检查数据目录中的 setup-code 文件，并使用最新的代码。'
  await nextTick()
  codeInput.value?.focus()
}

async function verify() {
  const value = code.value.trim()
  const result = await setupStatus(value)
  if (result === 'valid') {
    go('create')
    verified.value = value
  } else if (result === 'complete') completed()
  else await requireNewCode(result)
}

async function establish() {
  const user = await api<User>('account/me')
  name.value = ''
  password.value = ''
  code.value = ''
  verified.value = ''
  emit('authenticated', user)
}

async function saveAccount() {
  const detail = newPasswordError(password.value)
  if (detail) {
    error.value = detail
    passInput.value?.focus()
    return
  }
  const creating = step.value === 'create'
  try {
    await api('account/setup', 'POST', creating
      ? { name: name.value.trim(), code: verified.value, password: password.value }
      : { code: code.value.trim(), password: password.value })
  } catch (reason) {
    if (reason instanceof ApiError && reason.status === 401) {
      if (creating) {
        const status = await setupStatus(verified.value)
        if (status === 'complete') completed()
        else await requireNewCode(status === 'expired' ? 'expired' : 'invalid')
      } else {
        error.value = '邀请或重置码无效、已用过或过期。请向管理员索取新代码。'
        codeInput.value?.focus()
      }
      return
    }
    throw reason
  }
  if (creating) {
    try { await establish() } catch {
      go('login')
      emit('setup-complete')
      message.value = '管理员已创建，但未能自动进入工作台。请用新账户登录。'
    }
  } else {
    go('login')
    message.value = '密码已设置。请使用你的用户名和新密码登录。'
  }
}

// 密码验证和二步验证分成两个界面步骤，只有建立会话后才通知上层。
async function signIn() {
  const checkingCode = step.value === 'mfa'
  try {
    const result = await api<{ ok?: true; mfa_required?: true }>('account/login', 'POST', {
      name: name.value.trim(), password: password.value, ...(checkingCode ? { code: code.value.trim() } : {}),
    })
    if (result.mfa_required) go('mfa')
    else await establish()
  } catch (reason) {
    if (reason instanceof ApiError && reason.status === 401) {
      error.value = checkingCode
        ? (recovery.value ? '恢复码无效或已用过。请使用另一个恢复码，或返回验证码。' : '验证码无效或已过期。请使用最新验证码，或改用恢复码。')
        : '用户名或密码不正确。请检查后重试。'
      if (checkingCode) codeInput.value?.focus()
      else passInput.value?.focus()
    } else throw reason
  }
}

async function signInWithPasskey() {
  if (!name.value.trim()) {
    error.value = '请先输入用户名，再使用通行密钥。'
    nameInput.value?.focus()
    return
  }
  try { await loginPasskey(name.value.trim()) }
  catch (reason) {
    if (reason instanceof DOMException && ['NotAllowedError', 'AbortError'].includes(reason.name)) {
      error.value = '通行密钥验证已取消或超时。可以重试，或改用密码。'
      return
    }
    if (reason instanceof ApiError && reason.status === 401) {
      error.value = '未能验证此账户的通行密钥。请核对用户名，或改用密码。'
      return
    }
    throw reason
  }
  await establish()
}

function toggleRecovery() {
  recovery.value = !recovery.value
  error.value = ''
  code.value = ''
  void nextTick(() => codeInput.value?.focus())
}
</script>

<template>
  <section ref="stepCard" class="panel auth auth-flow" :aria-busy="busy">
    <ol v-if="step === 'verify' || step === 'create'" class="setup-steps" aria-label="首装进度">
      <li :aria-current="step === 'verify' ? 'step' : undefined" :class="{ checked: step === 'create' }">
        <span><UiIcon v-if="step === 'create'" name="check" /><template v-else>1</template></span>验证首装码
      </li>
      <li :aria-current="step === 'create' ? 'step' : undefined"><span>2</span>创建管理员</li>
      <li><span>3</span>进入工作台</li>
    </ol>
    <PageHeader :title="titles[step]" :description="descriptions" />
    <TaskFeedback :message="error" tone="error" />
    <TaskFeedback :message="message || notice || ''" tone="info" />

    <form v-if="step === 'verify'" @submit.prevent="run(verify)">
      <label>一次性首装码<input ref="codeInput" v-model="code" type="password" autocomplete="off" spellcheck="false" required /></label>
      <TaskButton class="primary" :pending="pending === 'verify'" pending-text="正在验证…">验证首装码</TaskButton>
    </form>

    <form v-else-if="step === 'create' || step === 'enroll'" :key="step" @submit.prevent="run(saveAccount)">
      <label v-if="step === 'create'">管理员用户名<input ref="nameInput" v-model="name" autocomplete="username" autocapitalize="none" required /></label>
      <label v-else>一次性邀请或重置码<input ref="codeInput" v-model="code" type="password" autocomplete="off" required /></label>
      <label>新密码<input ref="passInput" v-model="password" type="password" autocomplete="new-password" aria-describedby="new-password-hint" required /></label>
      <p id="new-password-hint" class="field-hint">使用 12 到 256 字节，支持密码管理器和粘贴。</p>
      <TaskButton class="primary" :pending="pending === step" pending-text="正在保存…">{{ step === 'create' ? '创建管理员并进入工作台' : '设置密码' }}</TaskButton>
      <button type="button" class="plain" :disabled="busy" @click="go(step === 'create' ? 'verify' : 'login')">{{ step === 'create' ? '返回首装码验证' : '返回登录' }}</button>
    </form>

    <form v-else-if="step === 'login'" @submit.prevent="run(signIn)">
      <label>用户名<input ref="nameInput" v-model="name" autocomplete="username" autocapitalize="none" required /></label>
      <label>密码<input ref="passInput" v-model="password" type="password" autocomplete="current-password" required /></label>
      <TaskButton class="primary" :disabled="busy" :pending="pending === 'login'" pending-text="正在登录…">登录</TaskButton>
      <TaskButton v-if="passkeys" type="button" :disabled="busy" :pending="pending === 'passkey'" pending-text="正在验证…" @click="run(signInWithPasskey)">使用通行密钥</TaskButton>
      <button type="button" class="plain auth-secondary" :disabled="busy" @click="go('enroll')">使用邀请或重置码</button>
    </form>

    <form v-else :key="recovery ? 'recovery' : 'otp'" @submit.prevent="run(signIn)">
      <label>{{ recovery ? '一次性恢复码' : '验证码' }}
        <input ref="codeInput" v-model="code" :type="recovery ? 'password' : 'text'"
          :autocomplete="recovery ? 'off' : 'one-time-code'" :inputmode="recovery ? undefined : 'numeric'"
          :pattern="recovery ? undefined : '[0-9]{6}'" spellcheck="false" required />
      </label>
      <TaskButton class="primary" :pending="pending === 'mfa'" pending-text="正在验证…">验证并登录</TaskButton>
      <div class="split">
        <button type="button" class="plain" :disabled="busy" @click="go('login')">返回登录</button>
        <button type="button" class="plain" :disabled="busy" @click="toggleRecovery">{{ recovery ? '使用验证码' : '使用恢复码' }}</button>
      </div>
    </form>
  </section>
</template>
