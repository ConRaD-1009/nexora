<script setup lang="ts">
/** 管理升级来源和检查计划，区分安装请求已提交、服务重启及最终安装结果。 */

import { computed, onMounted, onUnmounted, reactive, ref } from 'vue'
import { api, ApiError } from '../api'
import { errorText } from '../account/types'
import ConfirmDialog, { type Confirmation } from '../ui/ConfirmDialog.vue'
import PageHeader from '../ui/PageHeader.vue'
import SettingsRow from '../ui/SettingsRow.vue'
import SettingSwitch from '../ui/SettingSwitch.vue'
import StatusBadge from '../ui/StatusBadge.vue'
import TaskFeedback from '../ui/TaskFeedback.vue'

const repoPattern = '[a-zA-Z0-9_.\\x2D]+'
type Provider = 'github' | 'gitea'
type Config = { provider:Provider; owner:string; repository:string; check_hours:number; auto_check:boolean; auto_install:boolean }
type State = Config & {
  token_configured:boolean; gitea_base:string|null; checked_at:number|null;
  check_status:'available'|'current'|'failed'|'install_failed'|null; latest_version:string|null;
  installed:string; install_available:boolean; pending:boolean;
  result:null|{ outcome:'rejected'|'installed'|'install_failed'|'restart_failed'; version:string|null; finished_at:number };
}
const state = ref<State>()
const form = reactive<Config>({provider:'github',owner:'',repository:'',check_hours:24,auto_check:false,auto_install:false})
const token = ref('')
const clearToken = ref(false)
const deb = ref<File>()
const signature = ref<File>()
const uploadInputKey = ref(0)
const busy = ref('')
const error = ref('')
const notice = ref('')
const queued = ref(false)
const refreshingAfterRestart = ref(false)
const confirmation = ref<(Confirmation & { source:'repo'|'upload'; version?:string })|null>(null)
const config = (value:Config) => ({provider:value.provider,owner:value.owner,repository:value.repository,
  check_hours:value.check_hours,auto_check:value.auto_check,auto_install:value.auto_install})
const sameSource = computed(() => form.provider === state.value?.provider && form.owner === state.value?.owner && form.repository === state.value?.repository)
const changed = computed(() => state.value && (JSON.stringify(config(form)) !== JSON.stringify(config(state.value)) || Boolean(token.value) || clearToken.value))
const locked = computed(() => Boolean(busy.value || state.value?.pending || queued.value))
const time = (unix:number) => new Intl.DateTimeFormat('zh-CN',{dateStyle:'short',timeStyle:'short'}).format(unix * 1000)
const resultLabels = {
  installed:'安装已完成。当前运行版本见上方。', rejected:'签名或版本检查未通过，安装未执行。',
  install_failed:'安装失败，请在主机检查升级服务日志。', restart_failed:'安装完成，但服务未能启动。请在主机检查。',
}
const checkLabels = {available:'有可用升级',current:'未找到更高版本的已签名安装包',failed:'检查失败',install_failed:'找到更高版本，但自动下载或验证失败'}
let poll = 0
let downSince = 0
// 轮询只更新状态；首次读取或保存后才同步表单，避免覆盖正在编辑的来源配置。
async function load(sync = false) {
  const latest = await api<State>('system/upgrade')
  if (sync || !state.value) {
    Object.assign(form, config(latest))
    token.value = ''
    clearToken.value = false
  }
  if (!latest.pending) queued.value = false
  state.value = latest
  refreshingAfterRestart.value = false
  downSince = 0
}
async function run(label:string, task:() => Promise<void>) {
  if (busy.value) return
  error.value = notice.value = ''
  busy.value = label
  try { await task() } catch (reason) { error.value = errorText(reason) }
  finally { busy.value = '' }
}
function check() {
  void run('正在检查仓库…',async () => {
    try { await api('system/upgrade/check','POST') }
    finally { await load().catch(() => {}) }
    notice.value = state.value?.latest_version ? '找到更高版本。' : '未找到更高版本的已签名安装包。'
  })
}
function save() {
  if (!changed.value) return
  const next = {...config(form), token:token.value || null, clear_token:clearToken.value}
  void run('正在保存…', async () => {
    await api('system/upgrade','PUT',next)
    await load(true)
    notice.value = '升级设置已保存。'
  })
}
function choose(event:Event, file:'deb'|'signature') {
  const value = (event.target as HTMLInputElement).files?.[0]
  if (file === 'deb') deb.value = value
  else signature.value = value
  error.value = ''
}
function confirmUpload() {
  if (!deb.value || !signature.value) return
  if (deb.value.size > 128 * 1024 * 1024 || signature.value.size > 4096) {
    error.value = '安装包须不超过 128 MiB，签名须不超过 4 KiB。'
    return
  }
  confirmation.value = {
    source:'upload',title:'上传并安装软件包？',action:'上传并升级',
    detail:'将核验「' + deb.value.name + '」的签名与版本。只有更高版本可以安装，安装时服务会短暂中断。',
  }
}
function confirmRemote() {
  const version = state.value?.latest_version
  if (!version) return
  confirmation.value = {source:'repo',version,title:'安装 ' + version + '？',action:'安装升级',
    detail:'将从已保存的仓库下载签名安装包。安装时服务会短暂中断。'}
}
// 仓库与上传最终都只提交安装请求，实际结果由服务端升级状态给出。
function apply() {
  const request = confirmation.value
  confirmation.value = null
  if (!request) return
  void run(request.source === 'repo' ? '正在下载并验证安装包…' : '正在接收并验证安装包…', async () => {
    let item: {version:string}
    if (request.source === 'repo') {
      item = await api('system/upgrade/install','POST',{version:request.version})
    } else {
      if (!deb.value || !signature.value) return
      const bytes = new Uint8Array(await signature.value.arrayBuffer())
      const response = await fetch('/api/system/upgrade/upload', {
        method:'POST',cache:'no-store',body:deb.value,
        headers:{'X-Nexora-Package-Signature':btoa(String.fromCharCode(...bytes))},
      })
      if (!response.ok) {
        const detail = await response.json().catch(() => ({}))
        throw new ApiError(response.status,detail.error || '上传失败，请检查主机限制和连接状态。')
      }
      item = await response.json()
      deb.value = signature.value = undefined
      uploadInputKey.value++
    }
    queued.value = true
    notice.value = '版本 ' + item.version + ' 已提交给安装服务。'
    await load().catch(() => { refreshingAfterRestart.value = true })
  })
}
onMounted(() => {
  void run('正在获取升级设置…',() => load(true))
  // 升级期间服务可能短暂断开，轮询恢复后再刷新版本与结果。
  poll = window.setInterval(() => {
    if ((!state.value && !queued.value) || busy.value || document.hidden) return
    void load().catch(() => {
      if (state.value?.pending || queued.value) {
        refreshingAfterRestart.value = true
        downSince ||= Date.now()
        if (Date.now() - downSince > 60_000) {
          error.value = '服务尚未重新连通，请在主机检查 Nexora 服务。'
          queued.value = false
        }
      }
    })
  },5000)
})
onUnmounted(() => window.clearInterval(poll))
</script>

<template>
  <PageHeader title="软件升级" description="从仓库检查发布，或上传签名的 Debian 安装包。仅支持升级。" />
  <div class="stack">
    <TaskFeedback :message="error" tone="error" />
    <TaskFeedback :pending="!!busy || refreshingAfterRestart" :message="busy || (refreshingAfterRestart ? '正在等待服务重新连通…' : notice)" tone="info" />
    <section v-if="!state && !busy" class="panel">
      <button type="button" @click="run('正在获取升级设置…', () => load(true))">重新获取升级设置</button>
    </section>
    <template v-else-if="state">
      <section class="panel">
        <h2>版本与安装状态</h2>
        <dl class="summary">
          <div><dt>当前版本</dt><dd class="data-number">{{ state.installed }}</dd></div>
          <div><dt>最近检查</dt><dd>{{ state.checked_at ? time(state.checked_at) : '尚未检查' }}</dd></div>
        </dl>
        <p v-if="!state.install_available" class="field-hint">网页安装需要 Debian 软件包、systemd 升级服务和可信发布公钥。</p>
        <p v-if="state.pending || queued" role="status"><StatusBadge tone="warning" :pending="!refreshingAfterRestart && !busy">安装请求处理中</StatusBadge></p>
        <p v-else-if="state.result" role="status">
          <StatusBadge :tone="state.result.outcome === 'installed' ? 'success' : 'error'">{{ resultLabels[state.result.outcome] }}</StatusBadge>
          <span class="muted"> {{ state.result.version || '' }} · {{ time(state.result.finished_at) }}</span>
        </p>
      </section>
      <section class="panel">
        <h2>仓库发布</h2>
        <p v-if="state.check_status" role="status">{{ state.latest_version ? '可用版本 ' + state.latest_version + '。' : '' }}{{ !state.latest_version && state.check_status === 'available' ? '未找到更高版本的已签名安装包' : checkLabels[state.check_status] }}</p>
        <div class="actions">
          <button type="button" :disabled="locked" @click="check">检查更新</button>
          <button v-if="state.latest_version" type="button" class="primary" :disabled="locked || !state.install_available" @click="confirmRemote">安装此版本</button>
        </div>
        <form @submit.prevent="save">
          <SettingsRow label="托管平台" :hint="state.gitea_base ? 'Gitea 主机为 ' + state.gitea_base : '使用 Gitea 时，先在主机配置实例地址。'">
            <template #default="{id, describedBy}">
              <select :id="id" v-model="form.provider" :aria-describedby="describedBy">
                <option value="github">GitHub</option><option value="gitea" :disabled="!state.gitea_base">Gitea</option>
              </select>
            </template>
          </SettingsRow>
          <SettingsRow label="所有者或组织">
            <template #default="{id}"><input :id="id" v-model.trim="form.owner" required maxlength="100" :pattern="repoPattern" /></template>
          </SettingsRow>
          <SettingsRow label="仓库名">
            <template #default="{id}"><input :id="id" v-model.trim="form.repository" required maxlength="100" :pattern="repoPattern" /></template>
          </SettingsRow>
          <SettingsRow label="仓库令牌（可选）" :hint="state.token_configured && sameSource ? '已加密保存。留空保留现有令牌。' : '公有仓库可留空。私有仓库需要可读取发布的令牌；更换仓库不会沿用旧令牌。'">
            <template #default="{id, describedBy}">
              <input :id="id" v-model="token" :aria-describedby="describedBy" type="password" autocomplete="new-password" maxlength="1024" :disabled="clearToken" />
              <label v-if="state.token_configured && sameSource" class="check"><input v-model="clearToken" type="checkbox" @change="token = clearToken ? '' : token" />清除已保存的令牌</label>
            </template>
          </SettingsRow>
          <SettingsRow label="定时检查">
            <template #default="{id}">
              <SettingSwitch :id="id" v-model="form.auto_check" :disabled="locked" @update:model-value="value => { if (!value) form.auto_install = false }" />
            </template>
          </SettingsRow>
          <SettingsRow v-if="form.auto_check" label="检查间隔（小时）" hint="请输入 1 至 168 之间的整数。">
            <template #default="{id, describedBy}"><input :id="id" v-model.number="form.check_hours" :aria-describedby="describedBy" type="number" min="1" max="168" required /></template>
          </SettingsRow>
          <SettingsRow v-if="form.auto_check" label="发现新版本时自动安装" hint="签名验证通过后安装，服务会短暂中断。未开启时，仅检查版本。">
            <template #default="{id, describedBy}">
              <SettingSwitch :id="id" v-model="form.auto_install" :aria-describedby="describedBy"
                :disabled="locked || (!state.install_available && !form.auto_install)" on-text="自动安装" off-text="不自动安装" />
            </template>
          </SettingsRow>
          <div class="actions"><button class="primary" type="submit" :disabled="locked || !changed">保存升级设置</button></div>
        </form>
      </section>
      <section class="panel">
        <h2>上传安装包</h2>
        <p class="muted">可以在不更改仓库与自动检查设置的情况下，上传签名安装包升级。</p>
        <form :key="uploadInputKey" @submit.prevent="confirmUpload">
          <SettingsRow label="Debian 安装包" hint="Nexora Workbench amd64 的 .deb 文件，不超过 128 MiB。">
            <template #default="{id,describedBy}"><input :id="id" :aria-describedby="describedBy" type="file" accept=".deb,application/vnd.debian.binary-package" :disabled="locked || !state.install_available" required @change="choose($event,'deb')" /></template>
          </SettingsRow>
          <SettingsRow label="安装包签名" hint="选择对应的 .asc 签名文件，不超过 4 KiB。">
            <template #default="{id,describedBy}"><input :id="id" :aria-describedby="describedBy" type="file" accept=".asc,.sig,application/pgp-signature" :disabled="locked || !state.install_available" required @change="choose($event,'signature')" /></template>
          </SettingsRow>
          <div class="actions"><button type="submit" :disabled="locked || !state.install_available || !deb || !signature">上传并升级</button></div>
        </form>
      </section>
    </template>
  </div>
  <ConfirmDialog :request="confirmation" @dismiss="confirmation = null" @confirm="apply" />
</template>
