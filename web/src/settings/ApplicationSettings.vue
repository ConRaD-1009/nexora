<script setup lang="ts">
/** 管理应用的存储与通知策略，为普通成员提供不含编辑操作的基础设置视图。 */

import { computed, onMounted, ref } from 'vue'
import { api } from '../api'
import { errorText } from '../account/types'
import ConfirmDialog, { type Confirmation } from '../ui/ConfirmDialog.vue'
import LoadingStatus from '../ui/LoadingStatus.vue'
import PageHeader from '../ui/PageHeader.vue'
import SettingsRow from '../ui/SettingsRow.vue'
import SettingSwitch from '../ui/SettingSwitch.vue'
import TaskButton from '../ui/TaskButton.vue'
import TaskFeedback from '../ui/TaskFeedback.vue'
import UiIcon from '../ui/UiIcon.vue'

const props = defineProps<{ app:'filedock'|'authdock'; readOnly?:boolean }>()
defineEmits<{ back: [] }>()
const labels = { filedock:'FileDock', authdock:'AuthDock' }
const events = { filedock:'文件保存成功', authdock:'用户确认应用授权' }
const channels = { bark:'Bark', webhook:'HTTPS Webhook', smtp:'SMTP' }
type Channel = { name:keyof typeof channels; enabled:boolean; subscribed:boolean }
type Settings = {
  storage: null | { used?:number; quota_mib:number; public_enabled:boolean; limit_mib:number; max_quota_mib?:number }
  notifications: { system_enabled:boolean; app_allowed:boolean; event_enabled:boolean; channels:Channel[] }
}
const loaded = ref<Settings>()
const busy = ref(false)
const notice = ref('')
const error = ref('')
const confirmation = ref<Confirmation|null>(null)
const quota = ref<number>()
const distribution = ref(false)
const allowed = ref(false)
const event = ref(false)
const selected = ref<Channel['name'][]>([])
const path = 'system/apps/' + props.app
const quotaError = ref('')
// 比较草稿与已保存快照，只有确实发生变化才允许保存。
const dirty = computed(() => {
  const original = loaded.value
  if (!original) return false
  return (
    original.storage && (original.storage.quota_mib !== quota.value || original.storage.public_enabled !== distribution.value)
    || original.notifications.app_allowed !== allowed.value || original.notifications.event_enabled !== event.value
    || original.notifications.channels.some(c => c.subscribed !== selected.value.includes(c.name))
  )
})
async function run(task: () => Promise<void>) {
  if (busy.value) return
  busy.value = true
  notice.value = error.value = ''
  try { await task() } catch (reason) { error.value = errorText(reason) }
  finally { busy.value = false }
}
async function load() {
  const value = await api<Settings>(path)
  loaded.value = value
  quota.value = value.storage?.quota_mib
  distribution.value = value.storage?.public_enabled ?? false
  allowed.value = value.notifications.app_allowed
  event.value = value.notifications.event_enabled
  selected.value = value.notifications.channels.filter(c => c.subscribed).map(c => c.name)
}
function save() {
  if (props.readOnly) return
  return run(async () => {
    const storage = loaded.value?.storage
    await api(path, 'PUT', {
      app_allowed: allowed.value,
      event_enabled: event.value,
      channels: selected.value,
      storage: storage ? { quota_mib:quota.value, public_enabled:distribution.value } : null,
    })
    if (loaded.value) {
      const notifications = loaded.value.notifications
      notifications.app_allowed = allowed.value
      notifications.event_enabled = event.value
      notifications.channels.forEach(c => { c.subscribed = selected.value.includes(c.name) })
      if (storage && typeof quota.value === 'number') {
        storage.quota_mib = quota.value
        storage.public_enabled = distribution.value
      }
    }
    notice.value = '应用设置已保存。'
  })
}
// 配额降低先做本地预检；服务端仍按最新用量校验。
function submit() {
  if (props.readOnly || !dirty.value || busy.value) return
  const storage = loaded.value?.storage
  if (storage && (typeof quota.value !== 'number' || quota.value * 1024 * 1024 < (storage.used ?? 0))) {
    quotaError.value = '配额不能低于文件库已用空间。'
    document.querySelector<HTMLInputElement>('[data-file-quota]')?.focus()
    return
  }
  if (storage?.public_enabled && !distribution.value) {
    confirmation.value = {title:'关闭 FileDock 公开分发？',detail:'所有公开链接暂不可用，各文件的发布记录会保留。',action:'关闭公开分发'}
  } else void save()
}
const formatSize = (bytes:number) => new Intl.NumberFormat('zh-CN', {maximumFractionDigits:2}).format(bytes / (1024 * 1024)) + ' MiB'
onMounted(() => void run(load))
</script>

<template>
  <div class="stack">
    <PageHeader :title="labels[app] + ' 设置'" :description="readOnly ? '只读。应用设置由系统管理员管理。' : '这些选项仅影响当前应用。'">
      <template #action><button type="button" @click="$emit('back')">返回设置</button></template>
    </PageHeader>
    <TaskFeedback :message="error" tone="error" />
    <TaskFeedback :message="notice" tone="success" />
    <section v-if="!loaded" class="panel">
      <LoadingStatus v-if="busy">正在获取应用设置…</LoadingStatus>
      <button v-else type="button" @click="run(load)">重新获取应用设置</button>
    </section>
    <template v-else-if="readOnly">
      <section v-if="loaded.storage" class="panel">
        <h2 class="icon-heading"><UiIcon name="storage" />储存空间与分发</h2>
        <dl class="summary">
          <div><dt>文件库配额</dt><dd class="data-number">{{ loaded.storage.quota_mib }} MiB</dd></div>
          <div><dt>单文件上限</dt><dd class="data-number">{{ loaded.storage.limit_mib }} MiB</dd></div>
          <div><dt>公开分发</dt><dd>{{ loaded.storage.public_enabled ? '已开启' : '已关闭' }}</dd></div>
        </dl>
      </section>
      <section class="panel">
        <h2 class="icon-heading"><UiIcon name="bell" />通知</h2>
        <dl class="summary">
          <div><dt>应用通知</dt><dd>{{ loaded.notifications.app_allowed ? '已允许' : '未允许' }}</dd></div>
          <div><dt>{{ events[app] }}</dt><dd>{{ loaded.notifications.event_enabled ? '已启用' : '已停用' }}</dd></div>
        </dl>
        <p v-if="!loaded.notifications.system_enabled" class="field-hint">系统通知已暂停。</p>
      </section>
    </template>
    <form v-else class="stack" @submit.prevent="submit">
      <section v-if="loaded.storage" class="panel">
        <h2 class="icon-heading"><UiIcon name="storage" />储存空间与分发</h2>
        <SettingsRow label="文件库配额（MiB）" :error="quotaError"
          :hint="'已用 ' + formatSize(loaded.storage.used ?? 0) + '。单文件上限 ' + loaded.storage.limit_mib + ' MiB。'">
          <template #default="{ id, describedBy, invalid }">
            <input :id="id" v-model.number="quota" data-file-quota type="number" min="1" :max="loaded.storage.max_quota_mib" :disabled="busy"
              required :aria-invalid="invalid" :aria-describedby="describedBy" @input="quotaError = ''" />
          </template>
        </SettingsRow>
        <SettingsRow label="允许公开分发" hint="开启后仍需在文件库手动发布文件后，访客才能下载。">
          <template #default="{ id, describedBy }">
            <SettingSwitch :id="id" v-model="distribution" :disabled="busy" :aria-describedby="describedBy" on-text="允许" off-text="不允许" />
          </template>
        </SettingsRow>
      </section>
      <section class="panel">
        <h2 class="icon-heading"><UiIcon name="bell" />通知</h2>
        <p v-if="!loaded.notifications.system_enabled" class="field-hint">系统通知已暂停。可以保存设置，恢复系统通知后才会发送新通知。</p>
        <SettingsRow label="允许此应用发送通知" hint="关闭后，尚未发送的应用通知会取消。">
          <template #default="{ id, describedBy }">
            <SettingSwitch :id="id" v-model="allowed" :disabled="busy" :aria-describedby="describedBy" on-text="允许" off-text="不允许" />
          </template>
        </SettingsRow>
        <SettingsRow :label="events[app]" hint="选择是否通知这类事件。关闭应用通知时保留此选择。">
          <template #default="{ id, describedBy }">
            <SettingSwitch :id="id" v-model="event" :disabled="!allowed || busy" :aria-describedby="describedBy" on-text="发送" off-text="不发送" />
          </template>
        </SettingsRow>
        <fieldset v-if="loaded.notifications.channels.length" class="settings-fieldset" :disabled="busy || !allowed || !event">
          <legend>投递通道</legend>
          <label v-for="channel in loaded.notifications.channels" :key="channel.name" class="check">
            <input v-model="selected" type="checkbox" :value="channel.name" />{{ channels[channel.name] }}{{ channel.enabled ? '' : '（已停用）' }}
          </label>
        </fieldset>
        <p v-else class="field-hint">尚未配置投递通道。请在「系统设置 → 通知」中配置。</p>
        <div class="actions"><TaskButton type="submit" class="primary" :pending="busy" pending-text="正在保存…" :disabled="!dirty">保存应用设置</TaskButton></div>
      </section>
    </form>
    <ConfirmDialog v-if="!readOnly" :request="confirmation" @confirm="confirmation = null; void save()" @dismiss="confirmation = null" />
  </div>
</template>
