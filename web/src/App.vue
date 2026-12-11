<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import AccountPage from './account/AccountPage.vue'
import AuthFlow from './account/AuthFlow.vue'
import UsersPage from './account/UsersPage.vue'
import { errorText, type User } from './account/types'
import { api, ApiError } from './api'
import FileDock from './FileDock.vue'
import AuthDockAdmin from './authdock/AuthDockAdmin.vue'
import GrantedApps from './authdock/GrantedApps.vue'
import Notifications from './Notifications.vue'
import RuntimePage from './operations/RuntimePage.vue'
import OperationRecords from './operations/OperationRecords.vue'
import AppShell from './ui/AppShell.vue'
import type { NavGroup } from './ui/NavigationList.vue'
import PageHeader from './ui/PageHeader.vue'
import StatusBadge from './ui/StatusBadge.vue'
import TaskFeedback from './ui/TaskFeedback.vue'
import UiIcon from './ui/UiIcon.vue'

const routes = { home:'/', files:'/tools/filedock', authdock:'/tools/authdock', notifications:'/settings/notifications', runtime:'/settings/runtime', audit:'/settings/audit', logs:'/settings/logs', backup:'/settings/backup', users:'/settings/users', account:'/account' } as const
type Page = keyof typeof routes
const labels = { home:'工作台', files:'FileDock 文件库', authdock:'AuthDock 应用接入', notifications:'通知', runtime:'运行状态', audit:'审计', logs:'系统日志', backup:'备份与恢复', users:'用户', account:'个人账户' }
function routePage(): Page {
  return (Object.keys(routes) as Page[]).find(key => routes[key] === location.pathname) ?? 'home'
}
const page = ref<Page>(routePage())
const current = ref<User>()
const health = ref<{version:string;status:'ok'|'unavailable'}>()
const checkingHealth = ref(false)
const setup = ref(false)
const loading = ref(true)
const startupFailed = ref(false)
const busy = ref(false)
const error = ref('')
const notice = ref('')
const admin = computed(() => current.value?.role === 'admin')
const groups = computed<NavGroup[]>(() => [
  { key:'home', items:[{key:'home', label:labels.home, icon:'home'}] },
  ...(admin.value ? [
    { key:'tools', label:'工具', icon:'folder', items:[{ key:'files', label:labels.files }, { key:'authdock', label:labels.authdock }] },
    { key:'settings', label:'系统设置', icon:'settings', items:(['runtime','users','notifications','audit','logs','backup'] as const).map(key => ({key,label:labels[key]})) },
  ] : []),
  { key:'account', items:[{ key:'account', label:labels.account, icon:'user' }] },
])
const section = computed(() => ['files', 'authdock'].includes(page.value) ? '工具' : ['runtime','users','notifications','audit','logs','backup'].includes(page.value) ? '系统设置' : undefined)
const healthText = computed(() => health.value?.status === 'ok' ? '正常' : health.value?.status === 'unavailable' ? '暂不可用' : '状态未知')

async function focusTitle() {
  await nextTick()
  document.querySelector<HTMLElement>('#main-content [data-page-title]')?.focus()
}

function open(key: string, replace = false) {
  if (!Object.hasOwn(routes, key)) return
  const next = key as Page
  if (routes[next] !== location.pathname) {
    if (replace) history.replaceState(null, '', routes[next])
    else history.pushState(null, '', routes[next])
  }
  page.value = next
  error.value = ''
  void focusTitle()
}

function onPopstate() {
  page.value = routePage()
  error.value = ''
  void focusTitle()
}

async function loadHealth() {
  if (checkingHealth.value) return
  checkingHealth.value = true
  try {
    const response = await fetch('/api/health', { cache:'no-store', signal:AbortSignal.timeout(6000) })
    const data = await response.json()
    health.value = (response.ok && data?.status === 'ok' || response.status === 503 && data?.status === 'unavailable')
      && typeof data.version === 'string' ? data : undefined
  } catch {
    health.value = undefined
  } finally {
    checkingHealth.value = false
  }
}

async function initialize() {
  loading.value = true
  startupFailed.value = false
  error.value = ''
  try {
    const user = await api<User>('account/me').catch(reason => {
      if (reason instanceof ApiError && reason.status === 401) return undefined
      throw reason
    })
    if (user) current.value = user
    else setup.value = (await api<{ setup_required:boolean }>('account/setup')).setup_required
  } catch (reason) {
    startupFailed.value = true
    error.value = errorText(reason)
  } finally { loading.value = false }
}

function authenticated(user: User) {
  current.value = user
  if (setup.value) open('home', true)
  setup.value = false
  notice.value = ''
  error.value = ''
  void loadHealth()
  void focusTitle()
}

function signedOut(message = '') {
  current.value = undefined
  setup.value = false
  notice.value = message
  open('home', true)
}

async function logout() {
  if (busy.value) return
  busy.value = true
  error.value = ''
  try {
    await api('account/logout', 'POST')
    signedOut('已退出登录。')
  } catch (reason) { error.value = errorText(reason) }
  finally { busy.value = false }
}

onMounted(() => {
  window.addEventListener('popstate', onPopstate)
  void initialize()
  void loadHealth()
})
onBeforeUnmount(() => window.removeEventListener('popstate', onPopstate))
</script>

<template>
  <AppShell :authenticated="Boolean(current)" :groups="groups" :current="page" :title="labels[page]"
    :section="section" :user="current?.name" :role="admin ? '管理员' : '成员'"
    :version="admin ? health?.version : undefined" :busy="busy" @navigate="open" @logout="logout">
    <TaskFeedback :message="error" tone="error" />
    <template v-if="!current">
      <section v-if="loading || startupFailed" class="panel auth">
        <PageHeader :title="loading ? '正在连接 Nexora' : '暂时无法连接'" />
        <p v-if="loading" role="status">正在检查此实例的账户状态…</p>
        <button v-else class="primary" @click="initialize">重新连接</button>
      </section>
      <AuthFlow v-else :setup="setup" :notice="notice" @authenticated="authenticated" @setup-complete="setup = false" />
    </template>

    <template v-else>
    <KeepAlive><FileDock v-if="page === 'files' && admin" /></KeepAlive>
    <template v-if="page === 'home'">
      <PageHeader title="工作台" :description="'欢迎，' + current.name">
        <template v-if="admin" #action>
          <button type="button" class="primary" @click="open('files')">打开文件库<UiIcon name="arrow" /></button>
        </template>
      </PageHeader>
      <div v-if="admin" class="stack workbench-content">
        <section class="panel workbench-card">
          <div class="card-heading"><span class="card-symbol"><UiIcon name="pulse" /></span><div><h2>服务状态</h2><p class="muted">当前 Nexora 实例的运行情况。</p></div></div>
          <dl class="summary service-summary">
            <div><dt>服务版本</dt><dd class="data-number">{{ health?.version ?? '未知' }}</dd></div>
            <div><dt>健康状态</dt><dd role="status"><StatusBadge :tone="healthText === '正常' ? 'success' : healthText === '暂不可用' ? 'warning' : 'neutral'">{{ checkingHealth ? '正在获取状态' : healthText }}</StatusBadge></dd></div>
          </dl>
          <div v-if="healthText !== '正常'" class="actions">
            <button class="plain" :disabled="checkingHealth" @click="loadHealth">重新获取状态</button>
          </div>
        </section>
        <section class="panel">
          <h2>工具</h2>
          <div class="available-tool">
            <span class="card-symbol"><UiIcon name="folder" /></span>
            <div><strong>FileDock 文件库</strong><p class="muted">管理文件与公开下载。</p></div>
            <button type="button" class="plain" aria-label="打开 FileDock 文件库" @click="open('files')"><UiIcon name="arrow" /></button>
          </div>
          <div class="available-tool">
            <span class="card-symbol"><UiIcon name="user" /></span>
            <div><strong>AuthDock 应用登录</strong><p class="muted">管理外部应用接入。</p></div>
            <button type="button" class="plain" aria-label="打开 AuthDock 应用接入" @click="open('authdock')"><UiIcon name="arrow" /></button>
          </div>
        </section>
      </div>
      <div v-else class="stack"><GrantedApps /><section class="panel workbench-card">
        <div class="card-heading"><span class="card-symbol"><UiIcon name="user" /></span><h2>个人账户</h2></div>
        <p class="muted">管理自己的登录方式、通行密钥和会话。</p>
        <div class="actions"><button class="plain" @click="open('account')">打开个人账户<UiIcon name="arrow" /></button></div>
      </section></div>
    </template>
    <AccountPage v-else-if="page === 'account'" :user="current" @signed-out="signedOut" @user-updated="current = $event" />
    <UsersPage v-else-if="page === 'users'" @signed-out="signedOut" @back="open('home')" />
    <RuntimePage v-else-if="page === 'runtime' || page === 'backup'" :key="page" :backup="page === 'backup'" @back="open('home')" />
    <OperationRecords v-else-if="page === 'audit' || page === 'logs'" :key="page" :kind="page" @back="open('home')" />
    <template v-else-if="!admin">
      <PageHeader title="无权访问" description="此页面仅对管理员开放。" />
      <section class="panel"><button class="primary" @click="open('home')">返回工作台</button></section>
    </template>
    <AuthDockAdmin v-else-if="page === 'authdock'" />
    <template v-else-if="page === 'notifications'">
      <PageHeader title="通知" description="管理通知通道与查看投递记录。" />
      <Notifications />
    </template>
    </template>
  </AppShell>
</template>
