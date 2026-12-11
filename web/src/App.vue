<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { api, loginPasskey, registerPasskey } from './api'
import logo from './assets/brand/nexora-mark.svg'
import FileDock from './FileDock.vue'
import AuthDock from './AuthDock.vue'
import Notifications from './Notifications.vue'

type User = {id:number; name:string; role:string; active:boolean; mfa:boolean}
const current = ref<User>()
const health = ref<{version:string;status:string}>()
const setup = ref(false)
const mode = ref('login')
const page = ref('home')
const form = ref({name:'', password:'', code:''})
const error = ref('')
const message = ref('')
const busy = ref(false)
const members = ref<User[]>([])
const invite = ref('')
const inviteCode = ref('')
const mfa = ref<{secret:string;uri:string}>()
const verify = ref('')
const recovery = ref<string[]>([])
const keys = ref<string[]>([])
const password = ref({current:'',replacement:''})
const admin = computed(() => current.value?.role === 'admin')
const labels:Record<string,string> = {home:'工作台',files:'FileDock 文件库',authdock:'AuthDock 应用登录',notifications:'系统设置 · 通知',users:'用户管理',account:'个人账户'}

async function run(job:()=>Promise<void>) {
  if (busy.value) return
  busy.value = true
  error.value = ''; message.value = ''
  try { await job() } catch (e) { error.value = (e as Error).message } finally { busy.value = false }
}
async function load() {
  health.value = await api<{version:string;status:string}>('health').catch(() => undefined)
  setup.value = (await api<{setup_required:boolean}>('account/setup')).setup_required
  current.value = await api<User>('account/me').catch(() => undefined)
  mode.value = setup.value ? 'setup' : 'login'
}
async function auth(kind: string) {
  if (kind === 'passkey') await loginPasskey(form.value.name)
  else if (mode.value === 'login') await api('account/login','POST',form.value)
  else {
    await api('account/setup','POST',form.value)
    setup.value = false
    mode.value = 'login'
    form.value.password = ''; form.value.code = ''
    message.value = '账户已设置，请登录。'
    return
  }
  form.value.password = ''; form.value.code = ''
  current.value = await api('account/me')
  page.value = 'home'
}
function clearSession() {
  current.value = undefined
  recovery.value = []; keys.value = []; mfa.value = undefined; inviteCode.value = ''; page.value = 'home'
  password.value = {current:'',replacement:''}
}
async function changePassword() {
  await api('account/password','POST',password.value)
  clearSession()
  message.value='密码已更新，原会话已撤销，请重新登录。'
}
async function endSession(all = false) {
  await api(all ? 'account/sessions/revoke' : 'account/logout','POST')
  clearSession()
}
async function open(target: string) {
  page.value = target
  inviteCode.value = ''
  recovery.value = []; mfa.value = undefined
  password.value = {current:'',replacement:''}
  if (target === 'users') await listUsers()
  if (target === 'account') await listKeys()
}
async function listUsers() { members.value = await api('account/users') }
async function listKeys() { keys.value = (await api<{credentials:string[]}>('account/passkeys')).credentials }
async function removePasskey(key:string) { if (confirm("删除这个通行密钥？")) { await api("account/passkeys/"+key,"DELETE"); await listKeys() } }
async function createMember() {
  inviteCode.value = (await api<{code:string}>('account/users','POST',{name:invite.value})).code
  invite.value = ''
  await listUsers()
}
async function manage(id:number,action:string) {
  if (!confirm(action === 'reset' ? '重置此账户并撤销所有会话和通行密钥？' : '停用此账户并撤销所有会话？')) return
  inviteCode.value = (await api<{code?:string}>('account/users/'+id,'POST',{action})).code || ''
  await listUsers()
}
async function enableMfa() {
  recovery.value = (await api<{codes:string[]}>('account/mfa','PUT',{secret:mfa.value?.secret,code:verify.value})).codes
  mfa.value = undefined
  verify.value = ''
  current.value = await api('account/me')
}
onMounted(() => run(load))
</script>

<template>
  <div class="shell">
    <aside>
      <div class="brand"><img :src="logo" alt="" /> Nexora</div>
      <p class="caption">自托管工具工作台</p>
      <nav v-if="current">
        <button v-for="key in (admin ? ['home','files','authdock','notifications','users','account'] : ['home','authdock','account'])" :key="key" :aria-current="page===key ? 'page' : undefined" @click="run(() => open(key))">{{ labels[key] }}</button>
      </nav>
      <div v-if="current" class="profile">
        <span>{{ current.name }}</span><small>{{ admin ? '管理员' : '成员' }}</small>
        <button @click="run(() => endSession())">退出</button>
      </div>
      <small v-if="health" class="version">Nexora {{ health.version }}</small>
    </aside>
    <main>
      <p class="error" v-if="error" role="alert">{{ error }}</p>
      <p class="message" v-if="message" role="status">{{ message }}</p>
      <section v-if="!current" class="panel auth">
        <span class="eyebrow">NEXORA WORKBENCH</span>
        <h1>{{ mode==='setup' ? '创建首位管理员' : mode==='enroll' ? '设置账户密码' : '登录工作台' }}</h1>
        <p v-if="mode==='setup'">请输入服务数据目录 setup-code 文件中的一次性首装码。</p>
        <form @submit.prevent="run(() => auth('password'))">
          <label v-if="mode !== 'enroll'">用户名<input v-model="form.name" autocomplete="username" required /></label>
          <label v-if="mode !== 'login'">一次性代码<input v-model="form.code" autocomplete="off" required /></label>
          <label>密码<input v-model="form.password" type="password" :autocomplete="mode==='login' ? 'current-password' : 'new-password'" required /></label>
          <label v-if="mode==='login'">二步验证码或恢复码（如已启用）<input v-model="form.code" autocomplete="one-time-code" /></label>
          <button class="primary" :disabled="busy">{{ mode==='login' ? '登录' : '设置密码' }}</button>
        </form>
        <div v-if="!setup" class="actions">
          <button v-if="mode==='login'" :disabled="!form.name || busy" @click="run(() => auth('passkey'))">使用通行密钥</button>
          <button @click="form.code=''; form.password=''; mode=mode==='login' ? 'enroll' : 'login'">{{ mode==='login' ? '使用邀请或重置码' : '返回登录' }}</button>
        </div>
      </section>
      <template v-else>
        <span class="eyebrow">NEXORA WORKBENCH</span>
        <h1>{{ labels[page] }}</h1>
        <section v-if="page==='home'" class="panel">
          <h2>欢迎，{{ current.name }}</h2>
          <p role="status">服务状态 · {{ health?.status==='ok' ? '正常' : '暂不可用' }}</p>
          <button v-if="admin" class="primary" @click="run(() => open('files'))">打开 FileDock</button>
        </section>
        <FileDock v-if="page==='files' && admin" />
        <AuthDock v-if="page==='authdock'" :admin="admin" />
        <Notifications v-if="page==='notifications' && admin" />
        <section v-if="page==='users' && admin" class="panel">
          <form class="actions" @submit.prevent="run(createMember)">
            <label>成员用户名<input v-model="invite" required /></label>
            <button class="primary" :disabled="busy">邀请成员</button>
          </form>
          <label v-if="inviteCode">一次性代码（24 小时内有效）<input :value="inviteCode" readonly @focus="($event.target as HTMLInputElement).select()" /></label>
          <ul class="rows">
            <li v-for="u in members" :key="u.id"><strong>{{ u.name }}</strong><span>{{ u.role==='admin' ? '管理员' : u.active ? '成员' : '已停用' }}</span>
              <div v-if="u.role==='member'" class="actions">
                <button @click="run(() => manage(u.id,'reset'))">重置</button>
                <button v-if="u.active" class="danger" @click="run(() => manage(u.id,'disable'))">停用</button>
              </div>
            </li>
          </ul>
        </section>
        <div v-if="page==='account'" class="stack">
          <section class="panel">
            <h2>修改密码</h2>
            <form @submit.prevent="run(changePassword)">
              <label>当前密码<input v-model="password.current" type="password" autocomplete="current-password" required /></label>
              <label>新密码<input v-model="password.replacement" type="password" autocomplete="new-password" required /></label>
              <button class="primary" :disabled="busy">修改密码并退出所有会话</button>
            </form>
          </section>
          <section class="panel">
            <h2>二步验证</h2>
            <p v-if="current.mfa">已启用。密码登录时需要验证码或一次性恢复码。</p>
            <button v-else-if="!mfa" @click="run(async () => {mfa=await api('account/mfa','POST')})">设置 TOTP</button>
            <form v-if="mfa" @submit.prevent="run(enableMfa)">
              <p>将以下密钥添加到验证器，然后输入当前验证码。</p>
              <input :value="mfa.secret" readonly aria-label="TOTP 密钥" />
              <label>验证码<input v-model="verify" inputmode="numeric" required /></label>
              <button class="primary">启用二步验证</button>
            </form>
            <div v-if="recovery.length" class="message"><p>请离线保存这些恢复码。每个只能用一次，离开此页面后不再显示。</p><code v-for="c in recovery" :key="c">{{ c }}<br /></code></div>
          </section>
          <section class="panel">
            <h2>通行密钥</h2>
            <button @click="run(async () => {await registerPasskey(); await listKeys()})">注册通行密钥</button>
            <ul class="rows"><li v-for="(key,i) in keys" :key="key"><span>通行密钥 {{ i+1 }} · {{ key.slice(-8) }}</span><button @click="run(() => removePasskey(key))">删除</button></li></ul>
          </section>
          <section class="panel"><h2>会话</h2><button class="danger" @click="run(() => endSession(true))">撤销我的全部会话</button></section>
        </div>
      </template>
    </main>
  </div>
</template>
