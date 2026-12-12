<script setup lang="ts">
/** 管理文件库的目录、详情和分发操作，并接入批量上传队列。 */

import { computed, nextTick, onActivated, onBeforeUnmount, onDeactivated, ref } from 'vue'
import { api } from './api'
import ActionMenu from './ui/ActionMenu.vue'
import ConfirmDialog, { type Confirmation } from './ui/ConfirmDialog.vue'
import CollectionPanel from './ui/CollectionPanel.vue'
import LoadingStatus from './ui/LoadingStatus.vue'
import PageHeader from './ui/PageHeader.vue'
import StatusBadge from './ui/StatusBadge.vue'
import TaskFeedback from './ui/TaskFeedback.vue'
import UiIcon from './ui/UiIcon.vue'
import UiSpinner from './ui/UiSpinner.vue'
import FileSymbol from './files/FileSymbol.vue'
import UploadQueue from './files/UploadQueue.vue'
import { displaySize, listFiles, newFolder, type Capacity, type Entry, type Listing } from './files/types'
import { droppedFiles, useUploads, type Selected } from './files/useUploads'

const listing = ref<Listing>()
const query = ref('')
const entries = computed(() => {
  const all = listing.value?.entries ?? []
  const term = query.value.trim().toLowerCase()
  return term ? all.filter(item => item.name.toLowerCase().includes(term)) : all
})
const capacity = ref<Capacity>()
const path = ref<Entry[]>([])
const parent = computed(() => path.value.at(-1)?.id ?? null)
const folder = ref('')
const creating = ref(false)
const dragging = ref(false)
const busy = ref(false)
const error = ref('')
const message = ref('')
const notice = ref('')
const shareLink = ref('')
const selectedId = ref('')
const selected = computed(() => listing.value?.entries.find(item => item.id === selectedId.value))
const editing = ref<'rename' | 'move'>()
const inputName = ref('')
const inputParent = ref<string | null>(null)
const editError = ref('')
const editControl = ref<HTMLInputElement | HTMLSelectElement>()
defineEmits<{ settings: [] }>()
const confirmation = ref<(Confirmation & { job: () => Promise<void> }) | null>(null)
const fileInput = ref<HTMLInputElement>()
const restoredInput = ref<HTMLInputElement>()
const directoryInput = ref<HTMLInputElement>()
const folderInput = ref<HTMLInputElement>()
const detailTitle = ref<HTMLElement>()
const listTitle = ref<HTMLElement>()
let opener: HTMLElement | null = null
let listScroll = 0
let sequence = 0
let capacityPoll: number | undefined

function errorText(issue: unknown) {
  return issue instanceof Error ? issue.message : '操作失败。请重试。'
}
// 用请求序号屏蔽较早的响应，避免快速切换时旧目录覆盖当前选择。
async function load(next = path.value) {
  const turn = ++sequence
  const value = await listFiles(next.at(-1)?.id ?? null)
  if (sequence !== turn) return
  listing.value = value
  capacity.value = value
  path.value = next
}
const { items, processing, results, enqueue, cancel, retry, clear } = useUploads(async () => {
  try { await load() } catch (issue) { error.value = errorText(issue) }
})
async function run(job: () => Promise<void>) {
  if (busy.value) return
  busy.value = true
  error.value = ''
  message.value = notice.value = ''
  try { await job() }
  catch (issue) { error.value = errorText(issue) }
  finally { busy.value = false }
}
async function browserOpen(next: Entry[]) {
  await load(next)
  query.value = ''
  selectedId.value = ''
  shareLink.value = ''
  editing.value = undefined
}
async function showCreate() {
  creating.value = true
  await nextTick()
  folderInput.value?.focus()
}
async function addFolder() {
  if (!folder.value.trim()) return
  await newFolder(folder.value.trim(), parent.value)
  query.value = ''
  folder.value = ''
  creating.value = false
  message.value = '目录已创建。'
  await load()
}
function addSelection(selection: Selected[]) {
  if (!listing.value) return
  error.value = ''
  message.value = notice.value = ''
  if (!selection.length) {
    notice.value = '没有找到可上传的文件。空目录可用「新建目录」创建。'
    return
  }
  enqueue(selection, parent.value, listing.value.limit)
}
function pick(event: Event) {
  const input = event.target as HTMLInputElement
  const selection = Array.from(input.files ?? [], file => ({ file, path: file.webkitRelativePath || file.name }))
  input.value = ''
  addSelection(selection)
}
function dragEnter(event: DragEvent) {
  if (!event.dataTransfer?.types.includes('Files')) return
  event.preventDefault()
  event.dataTransfer.dropEffect = 'copy'
  dragging.value = true
}
async function drop(event: DragEvent) {
  if (!event.dataTransfer?.types.includes('Files')) return
  event.preventDefault()
  dragging.value = false
  try { addSelection(await droppedFiles(event.dataTransfer)) }
  catch (issue) { error.value = '无法读取拖入的文件。请尝试使用上传按钮。' }
}
function dragLeave(event: DragEvent) {
  if (!(event.currentTarget as HTMLElement).contains(event.relatedTarget as Node | null)) dragging.value = false
}
function showDetails(entry: Entry, mode?: 'rename' | 'move') {
  if (entry.id !== selectedId.value) {
    shareLink.value = ''
    const active = document.activeElement
    opener = active instanceof HTMLElement ? active.closest('.action-menu')?.querySelector('button') ?? active : null
    listScroll = window.scrollY
  }
  selectedId.value = entry.id
  editing.value = mode
  editError.value = ''
  inputName.value = entry.name
  inputParent.value = entry.parent
  void nextTick(() => (editControl.value ?? detailTitle.value)?.focus())
}
// 详情关闭后，在可见列表中尽量恢复到原触发按钮。
async function closeDetails() {
  selectedId.value = ''
  shareLink.value = ''
  editing.value = undefined
  await nextTick()
  if (opener?.isConnected) opener.focus({ preventScroll:true })
  else listTitle.value?.focus({ preventScroll:true })
  window.scrollTo({ top:listScroll, behavior:'instant' })
  opener = null
}
// 移动目录时过滤自身和子目录；服务端仍会校验目标。
const destinations = computed(() => {
  const current = selected.value
  const folders = listing.value?.folders ?? []
  const byId = new Map(folders.map(item => [item.id, item]))
  return folders.map(item => {
    const names = [item.name]
    const seen = new Set([item.id])
    let invalid = item.id === current?.id
    let ancestor = item.parent
    while (ancestor && !seen.has(ancestor)) {
      seen.add(ancestor)
      if (ancestor === current?.id) invalid = true
      const folder = byId.get(ancestor)
      if (!folder) break
      names.unshift(folder.name)
      ancestor = folder.parent
    }
    return { id:item.id, label:names.join(' / '), invalid }
  }).sort((a, b) => a.label.localeCompare(b.label, 'zh-CN'))
})
async function update(entry: Entry, change: { name?:string; parent?:string | null; published?:boolean }) {
  await api('files/' + entry.id, 'PATCH', { name:entry.name, parent:entry.parent, ...change })
}
async function saveEdit() {
  const entry = selected.value
  if (!entry || !editing.value) return
  const mode = editing.value
  if (mode === 'rename' && !inputName.value.trim()) { editError.value = '请输入新名称。'; editControl.value?.focus(); return }
  editError.value = ''
  try {
    await update(entry, mode === 'rename' ? {name:inputName.value.trim()} : {parent:inputParent.value})
  } catch (issue) { editError.value = errorText(issue); editControl.value?.focus(); return }
  editing.value = undefined
  if (mode === 'move') await closeDetails()
  message.value = mode === 'rename' ? '名称已更新。' : '已移至选定目录。'
  await load()
  if (mode === 'rename') {
    if (!entries.value.some(item => item.id === entry.id)) query.value = ''
    detailTitle.value?.focus()
  }
}
async function remove(entry: Entry) {
  await api('files/' + entry.id, 'DELETE')
  if (selectedId.value === entry.id) await closeDetails()
  shareLink.value = ''
  await load()
  message.value = entry.directory ? '目录已删除。' : '文件已删除。'
}
function askRemove(entry: Entry) {
  confirmation.value = {
    title: `删除《${entry.name}》？`,
    detail: entry.directory ? '此目录及其内容都会被删除，无法恢复。' : '文件将从文件库删除。公开链接也将无法下载。',
    action: entry.directory ? '删除目录' : '删除文件',
    job: () => remove(entry),
  }
}
function publish(entry: Entry) {
  if (!entry.published) return void run(async () => {
    await update(entry, {published:true})
    await load()
    message.value = '文件已发布，可以复制公开链接。'
  })
  confirmation.value = {
    title: `下架《${entry.name}》？`,
    detail: '公开链接将无法下载，管理员仍可从文件库下载。',
    action:'下架文件',
    job: async () => {
      await update(entry, {published:false})
      shareLink.value = ''
      await load()
      message.value = '文件已下架。'
    },
  }
}
function confirmAction() {
  const job = confirmation.value?.job
  confirmation.value = null
  if (job) void run(job)
}

async function copy(entry: Entry) {
  message.value = notice.value = ''
  shareLink.value = new URL('/share/files/' + entry.id, location.origin).href
  try {
    await navigator.clipboard.writeText(shareLink.value)
    message.value = '公开链接已复制。'
  } catch {
    notice.value = '无法自动复制。请手动复制下面的公开链接。'
    await nextTick()
    restoredInput.value?.focus()
    restoredInput.value?.select()
  }
}

// 持续更新容量摘要；标签页隐藏且没有上传任务时跳过本次请求。
function startCapacityPolling() {
  capacityPoll = window.setInterval(async () => {
    if (!listing.value || (!processing.value && document.hidden)) return
    try { capacity.value = await api<Capacity>('files/capacity') } catch { /* A later successful refresh replaces cached capacity. */ }
  }, 3500)
}
onActivated(() => { void run(() => load()); startCapacityPolling() })
onDeactivated(() => window.clearInterval(capacityPoll))
onBeforeUnmount(() => window.clearInterval(capacityPoll))
</script>

<template>
  <div class="filedock stack" :class="{ 'filedock-detail-open': selected }">
    <div class="filedock-toolbar">
      <PageHeader title="FileDock 文件库" :pending="busy && !!listing" description="管理目录和文件，选择要公开分享的内容。">
        <template #action>
          <div v-if="listing" class="actions">
            <button type="button" :disabled="busy" @click="showCreate"><UiIcon name="folderPlus" />新建目录</button>
            <ActionMenu label="上传" icon="upload" primary>
              <button type="button" @click="fileInput?.click()"><UiIcon name="file" />上传文件</button>
              <button type="button" @click="directoryInput?.click()"><UiIcon name="folder" />上传目录</button>
            </ActionMenu>
          </div>
        </template>
      </PageHeader>
      <section v-if="listing && capacity" class="panel filedock-capacity">
        <div class="storage-meter">
          <div class="split">
            <h2 class="icon-heading"><UiIcon name="storage" />文件库容量</h2>
            <span class="data-number"><strong>{{ displaySize(capacity.used) }}</strong> / {{ displaySize(capacity.quota) }}</span>
          </div>
          <progress :value="capacity.used" :max="capacity.quota" aria-label="文件库已用容量" />
          <div class="split data-number"><small>上传暂占 {{ displaySize(capacity.pending) }}</small><small>单文件上限 {{ displaySize(capacity.limit) }}</small></div>
        </div>
        <div class="distribution">
          <div class="split">
            <h2 class="icon-heading"><UiIcon name="link" />公开分发</h2>
            <StatusBadge :tone="listing.public_enabled ? 'success' : 'neutral'">{{ listing.public_enabled ? '已开启' : '已关闭' }}</StatusBadge>
          </div>
          <div class="split">
            <small>{{ listing.public_enabled ? '仅已发布的文件可公开下载。' : '所有公开下载链接均不可用。' }}</small>
            <button type="button" class="plain" aria-label="打开应用设置" :disabled="busy" @click="$emit('settings')">应用设置<UiIcon name="chevron" /></button>
          </div>
        </div>
      </section>
    </div>

    <TaskFeedback :message="error" tone="error" />
    <TaskFeedback :message="notice || message" :tone="notice ? 'info' : 'success'" />
    <label v-if="shareLink" class="panel">公开链接<input ref="restoredInput" :value="shareLink" readonly @focus="($event.target as HTMLInputElement).select()" /></label>
    <LoadingStatus v-if="busy && !listing">正在获取文件库…</LoadingStatus>
    <div v-else-if="!listing"><button type="button" class="primary" @click="run(() => load())">重新加载文件库</button></div>
    <div v-else class="filedock-layout" :class="{ 'with-detail': selected }">
      <div class="stack filedock-listing" @dragover="dragEnter" @dragleave="dragLeave" @drop="drop">
        <UploadQueue :items="items" :processing="processing" :results="results" @cancel="cancel" @retry="retry" @clear="clear" />
        <CollectionPanel v-model="query" label="目录内容" kind="files" search="搜索当前目录" :count="entries.length" :total="listing.entries.length"
          empty-text="此目录为空，可以上传文件或新建目录。" class="filedock-files"
          :class="{ 'is-dragging':dragging, 'long-file-list': entries.length > 100 }">
          <template #title>
            <nav ref="listTitle" class="filedock-crumbs" aria-label="当前目录" tabindex="-1">
              <button type="button" class="plain" :aria-current="!path.length ? 'location' : undefined" :disabled="busy" @click="run(() => browserOpen([]))"><UiIcon name="folder" />根目录</button>
              <template v-for="(item, index) in path" :key="item.id">
                <UiIcon name="chevron" />
                <button type="button" class="plain" :aria-current="index === path.length - 1 ? 'location' : undefined" :disabled="busy" @click="run(() => browserOpen(path.slice(0, index + 1)))">{{ item.name }}</button>
              </template>
            </nav>
          </template>
          <template #tools>
            <button type="button" class="icon-button" :disabled="busy" aria-label="刷新目录" title="刷新目录" @click="run(() => load())"><UiIcon name="refresh" /></button>
          </template>
          <template #before>
            <form v-if="creating" class="filedock-create" @submit.prevent="run(addFolder)">
              <label>目录名称<input ref="folderInput" v-model="folder" required /></label>
              <div class="actions"><button class="primary" :disabled="busy || !folder.trim()">创建目录</button><button type="button" :disabled="busy" @click="creating = false">取消</button></div>
            </form>
            <div v-if="dragging" class="filedock-drop"><UiIcon name="upload" />松开以上传到当前目录</div>
          </template>
          <template #empty-action>
            <button type="button" @click="fileInput?.click()"><UiIcon name="upload" />选择文件</button>
            <small>也可将文件或目录拖到这里</small>
          </template>
          <template #columns>
            <div class="file-columns collection-labels" aria-hidden="true"><span>名称</span><span>大小</span><span>发布状态</span><span>操作</span></div>
          </template>
          <li v-for="entry in entries" :key="entry.id" class="file-columns" :class="{ 'is-selected': entry.id === selectedId }">
            <button type="button" class="plain file-name" :aria-current="entry.id === selectedId ? 'true' : undefined"
              @click="entry.directory ? run(() => browserOpen([...path, entry])) : showDetails(entry)">
              <FileSymbol :name="entry.name" :directory="entry.directory" /><span>{{ entry.name }}</span>
            </button>
            <small class="file-size data-number">{{ entry.directory ? '目录' : displaySize(entry.bytes) }}</small>
            <div class="file-badge">
              <StatusBadge v-if="!entry.directory" :icon="entry.published ? 'link' : 'lock'" :tone="entry.published && listing.public_enabled ? 'success' : 'neutral'">{{ entry.published ? '已发布' : '私有' }}</StatusBadge>
            </div>
            <div class="file-actions">
              <a v-if="!entry.directory" :href="'/api/files/' + entry.id" :aria-label="'下载 ' + entry.name" title="下载" download><UiIcon name="download" /></a>
              <ActionMenu class="file-action" :label="entry.name + ' 的操作'" icon="more" icon-only>
                <button type="button" @click="showDetails(entry)">详情</button>
                <a v-if="!entry.directory" :href="'/api/files/' + entry.id" download>下载</a>
                <button type="button" :disabled="busy" @click="showDetails(entry, 'rename')">改名</button>
                <button type="button" :disabled="busy" @click="showDetails(entry, 'move')">移动</button>
                <button v-if="!entry.directory && (entry.published || listing.public_enabled)" type="button" :disabled="busy" @click="publish(entry)">{{ entry.published ? '下架' : '发布' }}</button>
                <button v-if="entry.published && listing.public_enabled" type="button" @click="copy(entry)">复制公开链接</button>
                <button type="button" class="danger" :disabled="busy" @click="askRemove(entry)">删除</button>
              </ActionMenu>
            </div>
          </li>
          <template #footer><small class="collection-footer"><UiIcon name="upload" />可将文件或目录拖到此处上传</small></template>
        </CollectionPanel>
      </div>
      <aside v-if="selected" class="panel filedock-detail" aria-label="文件详情">
        <div class="split">
          <h2 ref="detailTitle" tabindex="-1" :aria-busy="busy">{{ selected.directory ? '目录详情' : '文件详情' }}<UiSpinner v-if="busy" /></h2>
          <button type="button" class="icon-button" aria-label="返回文件列表" @click="closeDetails"><UiIcon name="close" /></button>
        </div>
        <div class="file-preview">
          <FileSymbol :name="selected.name" :directory="selected.directory" />
          <strong>{{ selected.name }}</strong>
          <small v-if="!selected.directory" class="data-number">{{ displaySize(selected.bytes) }}</small>
        </div>
        <div class="actions">
          <a v-if="!selected.directory" class="button-link" :href="'/api/files/' + selected.id" download><UiIcon name="download" />下载文件</a>
          <button type="button" :disabled="busy" @click="showDetails(selected, 'rename')">改名</button>
          <button type="button" :disabled="busy" @click="showDetails(selected, 'move')">移动</button>
        </div>
        <form v-if="editing" class="file-edit-form" @submit.prevent="run(saveEdit)">
          <label v-if="editing === 'rename'">新名称<input ref="editControl" v-model="inputName" :aria-invalid="Boolean(editError)" :aria-describedby="editError ? 'file-edit-error' : undefined" required /></label>
          <label v-else>目标目录
            <select ref="editControl" v-model="inputParent" :aria-invalid="Boolean(editError)" :aria-describedby="editError ? 'file-edit-error' : undefined">
              <option :value="null">根目录</option>
              <option v-for="item in destinations" :key="item.id" :value="item.id" :disabled="item.invalid">{{ item.label }}{{ item.invalid ? '（不能移入）' : '' }}</option>
            </select>
          </label>
          <p v-if="editError" id="file-edit-error" class="field-error" role="alert">{{ editError }}</p>
          <div class="actions"><button class="primary" :disabled="busy || (editing === 'rename' ? inputName.trim() === selected.name : inputParent === selected.parent)">保存更改</button><button type="button" @click="editing = undefined">取消</button></div>
        </form>
        <section v-else-if="!selected.directory" class="file-sharing">
          <div class="split">
            <h3>发布状态</h3>
            <StatusBadge :icon="selected.published ? 'link' : 'lock'" :tone="selected.published && listing.public_enabled ? 'success' : 'neutral'">{{ selected.published ? '已发布' : '私有' }}</StatusBadge>
          </div>
          <p v-if="!listing.public_enabled" class="field-hint">公开分发已关闭，访客无法下载此文件。</p>
          <div class="actions">
            <button v-if="selected.published && listing.public_enabled" type="button" @click="copy(selected)"><UiIcon name="copy" />复制公开链接</button>
            <button v-if="selected.published || listing.public_enabled" type="button" class="plain" :disabled="busy" @click="publish(selected)">{{ selected.published ? '下架' : '发布' }}</button>
          </div>
        </section>
      </aside>
    </div>
    <input ref="fileInput" type="file" multiple hidden @change="pick" />
    <input ref="directoryInput" type="file" webkitdirectory multiple hidden @change="pick" />
    <ConfirmDialog :request="confirmation" @confirm="confirmAction" @dismiss="confirmation = null" />
  </div>
</template>
