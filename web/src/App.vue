<script setup lang="ts">
/** 装配登录后的工作台、角色导航和客户端路由。界面入口不替代服务端鉴权。 */

import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import AccountPage from './account/AccountPage.vue'
import AuthFlow from './account/AuthFlow.vue'
import UsersPage from './account/UsersPage.vue'
import { errorText, type User } from './account/types'
import { api, ApiError } from './api'
import FileDock from './FileDock.vue'
import ReadableFiles from './files/ReadableFiles.vue'
import AuthDockAdmin from './authdock/AuthDockAdmin.vue'
import GrantedApps from './authdock/GrantedApps.vue'
import Notifications from './Notifications.vue'
import RuntimePage from './operations/RuntimePage.vue'
import OperationRecords from './operations/OperationRecords.vue'
import SystemLogs from './operations/SystemLogs.vue'
import AppShell from './ui/AppShell.vue'
import type { NavGroup } from './ui/NavigationList.vue'
import LoadingStatus from './ui/LoadingStatus.vue'
import PageHeader from './ui/PageHeader.vue'
import StatusBadge from './ui/StatusBadge.vue'
import SettingsIndex from './settings/SettingsIndex.vue'
import ApplicationSettings from './settings/ApplicationSettings.vue'
import UpgradeSettings from './settings/UpgradeSettings.vue'
import TaskFeedback from './ui/TaskFeedback.vue'
import UiIcon from './ui/UiIcon.vue'

const routes = { settings:'/settings', upgrade:'/settings/upgrade', fileSettings:'/settings/apps/filedock', authSettings:'/settings/apps/authdock', home:'/', files:'/tools/filedock', authdock:'/tools/authdock', notifications:'/settings/notifications', runtime:'/settings/runtime', audit:'/settings/audit', logs:'/logs', backup:'/settings/backup', users:'/settings/users', account:'/account' } as const
type Page = keyof typeof routes
const labels = { settings:'设置', upgrade:'软件升级', fileSettings:'FileDock 设置', authSettings:'AuthDock 设置', home:'工作台', files:'FileDock 文件库', authdock:'AuthDock 应用接入', notifications:'通知', runtime:'运行状态', audit:'审计', logs:'系统日志', backup:'备份与恢复', users:'用户', account:'个人账户' }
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
const systems = [
  { key:'notifications', label:labels.notifications, detail:'通知总开关、通道和投递记录' },
  { key:'upgrade', label:labels.upgrade, detail:'仓库发布、自动检查和上传安装包' },
  { key:'runtime', label:labels.runtime, detail:'版本、数据库与监听状态' },
  { key:'users', label:labels.users, detail:'账户和管理权限' },
  { key:'audit', label:labels.audit, detail:'管理操作记录' },
  { key:'backup', label:labels.backup, detail:'主机侧备份与恢复说明' },
]
const apps = [
  { key:'fileSettings', label:'FileDock', detail:'储存配额、公开分发与通知' },
  { key:'authSettings', label:'AuthDock', detail:'应用授权通知' },
]
const settingsGroups = computed(() => [
  ...(admin.value ? [{ title:'系统设置', entries:systems }] : []),
  { title:'应用设置', entries:apps },
])
// 工作台只渲染当前角色可见的入口，系统权限以 API 对会话的校验为准。
const adminOnly = new Set<Page>(['runtime','users','notifications','audit','logs','backup','upgrade'])
const toolLabels = computed(() => admin.value ? { files:labels.files, authdock:labels.authdock }
  : { files:'FileDock 公开文件', authdock:'AuthDock 已授权应用' })
const pageTitle = computed(() => page.value === 'files' || page.value === 'authdock' ? toolLabels.value[page.value] : labels[page.value])

const groups = computed<NavGroup[]>(() => [
  { key:'home', items:[{key:'home', label:labels.home, icon:'home'}] },
  { key:'tools', label:'工具', icon:'folder', items:[{ key:'files', label:toolLabels.value.files }, { key:'authdock', label:toolLabels.value.authdock }] },
  ...(admin.value ? [{ key:'logs', items:[{key:'logs', label:labels.logs, icon:'logs'}] }] : []),
  { key:'settings', items:[{key:'settings', label:labels.settings, icon:'settings'}] },
  { key:'account', items:[{ key:'account', label:labels.account, icon:'user' }] },
])
const section = computed(() => ['files', 'authdock'].includes(page.value) ? '工具' :
  systems.some(entry => entry.key === page.value) ? '系统设置' : apps.some(entry => entry.key === page.value) ? '应用设置' : undefined)
const activePage = computed(() => section.value && section.value !== '工具' ? 'settings' : page.value)
const healthText = computed(() => health.value?.status === 'ok' ? '正常' : health.value?.status === 'unavailable' ? '暂不可用' : '状态未知')

async function focusTitle() {
  await nextTick()
  document.querySelector<HTMLElement>('#main-content [data-page-title]')?.focus()
}

// 导航同时更新地址和页标题焦点，兼容深链接和浏览器历史。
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

// 只把 401 视为未登录；其他异常进入连接失败状态，不误导为首装。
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
  <AppShell :authenticated="Boolean(current)" :groups="groups" :current="activePage" :title="pageTitle"
    :section="section" :user="current?.name" :role="admin ? '管理员' : '成员'"
    :version="admin ? health?.version : undefined" :busy="busy" @navigate="open" @logout="logout">
    <TaskFeedback :message="error" tone="error" />
    <template v-if="!current">
      <section v-if="loading || startupFailed" class="panel auth">
        <PageHeader :title="loading ? '正在连接 Nexora' : '暂时无法连接'" />
        <LoadingStatus v-if="loading">正在检查此实例的账户状态…</LoadingStatus>
        <button v-else class="primary" @click="initialize">重新连接</button>
      </section>
      <AuthFlow v-else :setup="setup" :notice="notice" @authenticated="authenticated" @setup-complete="setup = false" />
    </template>

    <template v-else>
    <KeepAlive><FileDock v-if="page === 'files' && admin" @settings="open('fileSettings')" /></KeepAlive>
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
            <div><dt>健康状态</dt><dd role="status"><StatusBadge :pending="checkingHealth" :tone="healthText === '正常' ? 'success' : healthText === '暂不可用' ? 'warning' : 'neutral'">{{ checkingHealth ? '正在获取状态' : healthText }}</StatusBadge></dd></div>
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
      <div v-else class="stack">
        <section class="panel">
          <h2>只读工具</h2>
          <div class="available-tool">
            <span class="card-symbol"><UiIcon name="folder" /></span>
            <div><strong>FileDock</strong><p class="muted">浏览与下载管理员已公开分发的文件。</p></div>
            <button type="button" class="plain" aria-label="打开 FileDock 公开文件" @click="open('files')"><UiIcon name="arrow" /></button>
          </div>
          <div class="available-tool">
            <span class="card-symbol"><UiIcon name="user" /></span>
            <div><strong>AuthDock</strong><p class="muted">查看已由本人授权的外部应用。</p></div>
            <button type="button" class="plain" aria-label="打开 AuthDock 已授权应用" @click="open('authdock')"><UiIcon name="arrow" /></button>
          </div>
        </section>
        <section class="panel workbench-card">
          <div class="card-heading"><span class="card-symbol"><UiIcon name="user" /></span><h2>个人账户</h2></div>
          <p class="muted">管理自己的登录方式、通行密钥和会话。</p>
          <div class="actions"><button class="plain" @click="open('account')">打开个人账户<UiIcon name="arrow" /></button></div>
        </section>
      </div>
    </template>
    <AccountPage v-else-if="page === 'account'" :user="current" @signed-out="signedOut" @user-updated="current = $event" />
    <template v-else-if="!admin && adminOnly.has(page)">
      <PageHeader title="无权访问" description="此页面仅对系统管理员开放。" />
      <section class="panel"><button class="primary" @click="open('home')">返回工作台</button></section>
    </template>
    <UsersPage v-else-if="page === 'users'" @signed-out="signedOut" @back="open('settings')" />
    <RuntimePage v-else-if="page === 'runtime' || page === 'backup'" :key="page" :backup="page === 'backup'" @back="open('settings')" />
    <OperationRecords v-else-if="page === 'audit'" @back="open('settings')" />
    <SystemLogs v-else-if="page === 'logs'" @back="open('home')" />
    <SettingsIndex v-else-if="page === 'settings'" :read-only="!admin" :descriptors="settingsGroups" @navigate="open" />
    <ApplicationSettings v-else-if="page === 'fileSettings' || page === 'authSettings'" :key="page"
      :app="page === 'fileSettings' ? 'filedock' : 'authdock'" :read-only="!admin" @back="open('settings')" />
    <UpgradeSettings v-else-if="page === 'upgrade'" />
    <AuthDockAdmin v-else-if="page === 'authdock' && admin" />
    <template v-else-if="page === 'authdock'">
      <PageHeader title="AuthDock 已授权应用" description="只读。查看本人已授权的应用及授权范围。个人授权可在个人账户中撤销。" />
      <GrantedApps />
    </template>
    <ReadableFiles v-else-if="page === 'files' && !admin" />
    <template v-else-if="page === 'notifications'">
      <PageHeader title="通知" description="管理通知通道与查看投递记录。" />
      <Notifications />
    </template>
    </template>
  </AppShell>
</template>
