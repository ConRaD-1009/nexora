<script setup lang="ts">
/** 显示实例实际运行配置与健康状态，并提供主机侧备份恢复说明。 */

import { onMounted, ref } from 'vue'
import { api, ApiError } from '../api'
import LoadingStatus from '../ui/LoadingStatus.vue'
import PageHeader from '../ui/PageHeader.vue'
import SettingsRow from '../ui/SettingsRow.vue'
import StatusBadge from '../ui/StatusBadge.vue'
import TaskFeedback from '../ui/TaskFeedback.vue'

type Runtime = { origin:string; listen:string; version:string; status:'ok'|'unavailable'; data_dir:string; web_dir:string; database_engine:'sqlite'|'mysql'; http_mode:'localhost'|'https_proxy' }
defineProps<{ backup?: boolean }>()
const emit = defineEmits<{ back:[] }>()
const state = ref<Runtime>()
const denied = ref(false)
const loading = ref(false)
const error = ref('')
async function load() {
  if (loading.value) return
  loading.value = true
  error.value = ''
  try { state.value = await api('system/runtime') }
  catch (issue) {
    if (issue instanceof ApiError && [401, 403].includes(issue.status)) { state.value = undefined; denied.value = true }
    else { state.value = undefined; error.value = issue instanceof Error ? issue.message : '获取运行信息失败。' }
  } finally { loading.value = false }
}
onMounted(() => void load())
</script>

<template>
  <template v-if="denied">
    <PageHeader title="无权访问" description="只有管理员可以查看运行管理。" />
    <section class="panel"><button class="primary" @click="emit('back')">返回工作台</button></section>
  </template>
  <template v-else>
    <PageHeader :title="backup ? '备份与恢复' : '运行状态'" :pending="loading && !!state"
      :description="backup ? '记录如何在主机上进行离线备份和恢复。' : '从当前实例读取服务版本、健康和主机配置。'">
      <template #action><button type="button" :disabled="loading" @click="load">重新获取状态</button></template>
    </PageHeader>
    <TaskFeedback :message="error" tone="error" />
    <LoadingStatus v-if="loading && !state">正在获取运行信息…</LoadingStatus>
    <template v-if="state">
      <template v-if="!backup">
        <section class="panel operations-section">
          <div class="split">
            <h2>服务信息</h2>
            <StatusBadge :tone="state.status === 'ok' ? 'success' : 'warning'">{{ state.status === 'ok' ? '正常' : '暂不可用' }}</StatusBadge>
          </div>
          <dl class="summary">
            <div><dt>服务版本</dt><dd class="data-number">{{ state.version }}</dd></div>
            <div><dt>规范服务地址</dt><dd>{{ state.origin }}</dd></div>
            <div><dt>获取状态</dt><dd role="status">{{ loading ? '正在刷新' : '获取成功' }}</dd></div>
          </dl>
        </section>
        <section class="panel">
          <h2>主机配置</h2><p class="muted">以下值来自启动环境，不能在网页中编辑。</p>
          <SettingsRow label="HTTP 监听地址" hint="由 NEXORA_LISTEN_ADDR 设置。">
            <template #default="{id, describedBy}"><input :id="id" :value="state.listen" :aria-describedby="describedBy" readonly /></template>
          </SettingsRow>
          <SettingsRow label="NEXORA_ORIGIN">
            <template #default="{id}"><input :id="id" :value="state.origin" readonly /></template>
          </SettingsRow>
          <SettingsRow label="数据目录">
            <template #default="{id}"><input :id="id" :value="state.data_dir" readonly /></template>
          </SettingsRow>
          <SettingsRow label="前端静态文件目录">
            <template #default="{id}"><input :id="id" :value="state.web_dir" readonly /></template>
          </SettingsRow>
        </section>
      </template>
      <section v-else class="panel backup-reading">
        <h2>备份范围</h2>
        <p>当前实例的数据目录为 <code>{{ state.data_dir }}</code>。备份时把它作为整体复制，不要只复制 SQLite 主文件。</p>
        <p v-if="state.database_engine === 'mysql'">本实例使用 MySQL 8.0。停止应用后，使用部署文档的 MySQL 工具导出一致性备份，并保存到数据目录之外。另保留数据目录中的 mysql-storage-id。恢复时配合同一份数据目录和启动配置，不要复制 SQLite 文件替代数据库备份。</p>
        <ul>
          <li v-if="state.database_engine === 'sqlite'">数据库 <code>nexora.sqlite3</code> 及同目录中存在的 SQLite 附属文件。</li>
          <li><code>objects/</code> 中的 FileDock 文件，与同一份数据库配套。</li>
          <li><code>instance.key</code>。恢复时需要原密钥解密二步验证、通知和 AuthDock 签名密钥。</li>
          <li>单独备份主机启动配置、<code>NEXORA_*</code> 环境变量和 HTTPS 反向代理配置。密钥和证书仅交给授权的主机维护人员。</li>
        </ul>
        <h2>离线备份</h2>
        <ol>
          <li>选择维护窗口，停止新的用户操作和上传。</li>
          <li>在前台运行的开发实例中按 <kbd>Ctrl</kbd> + <kbd>C</kbd> 并等进程退出。正式部署使用主机配置中对应的停止方式。</li>
          <li>停止后复制完整数据目录和启动配置，保护副本权限。不要混用不同时间的数据库、文件和密钥。</li>
        </ol>
        <h2>恢复与验证</h2>
        <ol>
          <li>先停服务并保留原数据目录，再将完整副本恢复到 <code>NEXORA_DATA_DIR</code> 指向的位置。MySQL 需单独恢复配套数据库备份。</li>
          <li>确认运行 Nexora 的用户可以读写数据目录和文件，密钥仅对获准的服务用户可读。固定 HTTPS Issuer 与备份时保持一致。</li>
          <li>按 README 中的原方式重新启动。开发环境从项目根目录运行 <code>cargo run --locked</code>。</li>
          <li>访问 <a :href="state.origin + '/api/health'">/api/health</a>，确认返回正常和预期版本，再测试登录及下载一个已知文件。</li>
        </ol>
        <p class="muted">本页只提供操作说明，不在浏览器中备份、不导入文件，也不会修改主机数据。</p>
      </section>
    </template>
  </template>
</template>
