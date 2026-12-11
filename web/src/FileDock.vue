<script setup lang="ts">
import { computed, nextTick, onActivated, onBeforeUnmount, onDeactivated, onMounted, ref } from 'vue'
import { api } from './api'
import ActionMenu from './ui/ActionMenu.vue'
import ConfirmDialog, { type Confirmation } from './ui/ConfirmDialog.vue'
import DataList from './ui/DataList.vue'
import PageHeader from './ui/PageHeader.vue'
import StatusBadge from './ui/StatusBadge.vue'
import TaskFeedback from './ui/TaskFeedback.vue'
import UiIcon from './ui/UiIcon.vue'
import UploadQueue from './files/UploadQueue.vue'
import { displaySize, listFiles, newFolder, type Capacity, type Entry, type Listing } from './files/types'
import { droppedFiles, useUploads, type Selected } from './files/useUploads'

const listing = ref<Listing>()
const capacity = ref<Capacity>()
const path = ref<Entry[]>([])
const parent = computed(() => path.value.at(-1)?.id ?? null)
const folder = ref('')
const creating = ref(false)
const dragging = ref(false)
const busy = ref(false)
const error = ref('')
const message = ref('')
const shareLink = ref('')
const selectedId = ref('')
const selected = computed(() => listing.value?.entries.find(item => item.id === selectedId.value))
const editing = ref<'rename' | 'move'>()
const inputName = ref('')
const inputParent = ref<string | null>(null)
const editError = ref('')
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
  message.value = ''
  try { await job() }
  catch (issue) { error.value = errorText(issue) }
  finally { busy.value = false }
}
async function browserOpen(next: Entry[]) {
  await load(next)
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
  folder.value = ''
  creating.value = false
  message.value = '目录已创建。'
  await load()
}
function addSelection(selection: Selected[]) {
  if (!listing.value) return
  error.value = ''
  message.value = ''
  if (!selection.length) {
    message.value = '没有找到可上传的文件。空目录可用「新建目录」创建。'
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
  if (!selected.value) {
    const active = document.activeElement
    opener = active instanceof HTMLElement ? active.closest('.action-menu')?.querySelector('button') ?? active : null
    listScroll = window.scrollY
  }
  selectedId.value = entry.id
  editing.value = mode
  editError.value = ''
  inputName.value = entry.name
  inputParent.value = entry.parent
  void nextTick(() => detailTitle.value?.focus())
}
async function closeDetails() {
  selectedId.value = ''
  editing.value = undefined
  await nextTick()
  if (opener?.isConnected) opener.focus({ preventScroll:true })
  else listTitle.value?.focus({ preventScroll:true })
  window.scrollTo({ top:listScroll, behavior:'instant' })
  opener = null
}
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
  if (mode === 'rename' && !inputName.value.trim()) { editError.value = '请输入新名称。'; return }
  editError.value = ''
  try {
    await update(entry, mode === 'rename' ? {name:inputName.value.trim()} : {parent:inputParent.value})
  } catch (issue) { editError.value = errorText(issue); return }
  editing.value = undefined
  if (mode === 'move') await closeDetails()
  message.value = mode === 'rename' ? '名称已更新。' : '已移至选定目录。'
  await load()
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
async function setDistribution(enabled: boolean) {
  await api('files/settings', 'POST', { public_enabled:enabled })
  shareLink.value = ''
  await load()
  message.value = enabled ? '公开分发已开启。仅主动发布的文件可公开下载。' : '公开分发已关闭。现有公开链接暂不可用。'
}
function toggleDistribution() {
  if (!listing.value?.public_enabled) return void run(() => setDistribution(true))
  confirmation.value = {
    title:'关闭公开分发？', detail:'所有公开链接暂不可用。各文件的发布记录会保留。',
    action:'关闭公开分发', job:() => setDistribution(false),
  }
}
async function copy(entry: Entry) {
  shareLink.value = new URL('/share/files/' + entry.id, location.origin).href
  try {
    await navigator.clipboard.writeText(shareLink.value)
    message.value = '公开链接已复制。'
  } catch {
    message.value = '无法自动复制。请手动复制下面的公开链接。'
    await nextTick()
    restoredInput.value?.focus()
    restoredInput.value?.select()
  }
}

onMounted(() => void run(() => load()))
function startCapacityPolling() {
  capacityPoll = window.setInterval(async () => {
    if (!listing.value || (!processing.value && document.hidden)) return
    try { capacity.value = await api<Capacity>('files/capacity') } catch { /* A later successful refresh replaces cached capacity. */ }
  }, 3500)
}
onActivated(startCapacityPolling)
onDeactivated(() => window.clearInterval(capacityPoll))
onBeforeUnmount(() => window.clearInterval(capacityPoll))
</script>

<template>
  <div class="filedock" :class="{ 'filedock-detail-open': selected }">
    <div class="filedock-toolbar">
      <PageHeader title="FileDock 文件库" description="管理文件、目录和公开下载。">
        <template #action>
          <div v-if="listing" class="actions">
            <button type="button" :disabled="busy" @click="showCreate">新建目录</button>
            <ActionMenu label="上传" icon="upload" primary>
              <button type="button" @click="fileInput?.click()">上传文件</button>
              <button type="button" @click="directoryInput?.click()">上传目录</button>
            </ActionMenu>
          </div>
        </template>
      </PageHeader>
    </div>

    <div class="filedock-layout" :class="{ 'with-detail': selected }">
      <div class="stack filedock-listing" @dragover="dragEnter" @dragleave="dragLeave" @drop="drop">
        <TaskFeedback :message="error" tone="error" />
        <TaskFeedback :message="message" tone="success" />
        <p v-if="busy && !listing" role="status">正在获取文件库…</p>
        <button v-else-if="!listing" type="button" class="primary" @click="run(() => load())">重新加载文件库</button>
        <template v-if="listing">
          <nav class="actions filedock-crumbs" aria-label="当前目录">
            <button type="button" class="plain" :aria-current="!path.length ? 'location' : undefined" :disabled="busy" @click="run(() => browserOpen([]))">根目录</button>
            <template v-for="(item, index) in path" :key="item.id">
              <UiIcon name="chevron" />
              <button type="button" class="plain" :aria-current="index === path.length - 1 ? 'location' : undefined" :disabled="busy" @click="run(() => browserOpen(path.slice(0, index + 1)))">{{ item.name }}</button>
            </template>
          </nav>
          <form v-if="creating" class="panel filedock-create" @submit.prevent="run(addFolder)">
            <label>目录名称<input ref="folderInput" v-model="folder" required /></label>
            <div class="actions"><button class="primary" :disabled="busy">创建目录</button><button type="button" @click="creating = false">取消</button></div>
          </form>
          <section v-if="capacity" class="panel filedock-capacity">
            <div class="split">
              <div class="stack">
                <div class="actions"><h2>文件库容量</h2><StatusBadge :tone="listing.public_enabled ? 'success' : 'neutral'">{{ listing.public_enabled ? '公开分发已开启' : '公开分发已关闭' }}</StatusBadge></div>
                <div class="actions muted data-number">
                  <span>已用 {{ displaySize(capacity.used) }} / {{ displaySize(capacity.quota) }}</span>
                  <span>上传暂占 {{ displaySize(capacity.pending) }}</span>
                  <span>单文件上限 {{ displaySize(capacity.limit) }}</span>
                </div>
              </div>
              <button type="button" :disabled="busy" @click="toggleDistribution">{{ listing.public_enabled ? '关闭公开分发' : '开启公开分发' }}</button>
            </div>
            <progress :value="capacity.used" :max="capacity.quota" aria-label="文件库已用容量" />
            <label v-if="shareLink">公开链接<input ref="restoredInput" :value="shareLink" readonly @focus="($event.target as HTMLInputElement).select()" /></label>
          </section>
          <UploadQueue :items="items" :processing="processing" :results="results" @cancel="cancel" @retry="retry" @clear="clear" />
          <section class="panel filedock-files" :class="{ 'is-dragging':dragging, 'long-file-list': listing.entries.length > 100 }">
            <div class="split">
              <h2 ref="listTitle" tabindex="-1">文件列表</h2>
              <div class="actions"><small>{{ dragging ? '松开以上传到当前目录' : '也可将文件或目录拖到这里' }}</small><button type="button" :disabled="busy" @click="run(() => load())">刷新目录</button></div>
            </div>
            <div v-if="listing.entries.length" class="file-columns file-column-labels" aria-hidden="true"><span>名称</span><span>大小</span><span>发布状态</span><span>操作</span></div>
            <DataList label="目录内容" :empty="!listing.entries.length" empty-text="此目录为空，可以上传文件或新建目录。">
              <li v-for="entry in listing.entries" :key="entry.id" class="file-columns">
                <button type="button" class="plain file-name" @click="entry.directory ? run(() => browserOpen([...path, entry])) : showDetails(entry)">
                  <UiIcon :name="entry.directory ? 'folder' : 'file'" /><span>{{ entry.name }}</span>
                </button>
                <small class="file-size data-number">{{ entry.directory ? '目录' : displaySize(entry.bytes) }}</small>
                <div class="file-badge">
                  <StatusBadge v-if="!entry.directory" :tone="entry.published && listing.public_enabled ? 'success' : 'neutral'">{{ entry.published ? '已发布' : '私有' }}</StatusBadge>
                </div>
                <ActionMenu class="file-action" :label="entry.name + ' 的操作'" icon="more" icon-only>
                  <button type="button" @click="showDetails(entry)">详情</button>
                  <a v-if="!entry.directory" :href="'/api/files/' + entry.id" download>下载</a>
                  <button type="button" :disabled="busy" @click="showDetails(entry, 'rename')">改名</button>
                  <button type="button" :disabled="busy" @click="showDetails(entry, 'move')">移动</button>
                  <button v-if="!entry.directory && (entry.published || listing.public_enabled)" type="button" :disabled="busy" @click="publish(entry)">{{ entry.published ? '下架' : '发布' }}</button>
                  <button v-if="entry.published && listing.public_enabled" type="button" @click="copy(entry)">复制公开链接</button>
                  <button type="button" class="danger" :disabled="busy" @click="askRemove(entry)">删除</button>
                </ActionMenu>
              </li>
            </DataList>
          </section>
        </template>
      </div>
      <aside v-if="selected" class="panel filedock-detail" aria-label="文件详情">
        <div class="split">
          <h2 ref="detailTitle" tabindex="-1">{{ selected.directory ? '目录详情' : '文件详情' }}</h2>
          <button type="button" class="icon-button" aria-label="返回文件列表" @click="closeDetails"><UiIcon name="close" /></button>
        </div>
        <p class="filedock-detail-name"><strong>{{ selected.name }}</strong></p>
        <p v-if="!selected.directory" class="data-number muted">{{ displaySize(selected.bytes) }} · {{ selected.published ? '已发布' : '私有' }}</p>
        <div class="actions">
          <a v-if="!selected.directory" class="button-link" :href="'/api/files/' + selected.id" download>下载文件</a>
          <button type="button" @click="showDetails(selected, 'rename')">改名</button>
          <button type="button" @click="showDetails(selected, 'move')">移动</button>
        </div>
        <form v-if="editing" class="file-edit-form" @submit.prevent="run(saveEdit)">
          <label v-if="editing === 'rename'">新名称<input v-model="inputName" :aria-invalid="Boolean(editError)" :aria-describedby="editError ? 'file-edit-error' : undefined" required /></label>
          <label v-else>目标目录
            <select v-model="inputParent" :aria-invalid="Boolean(editError)" :aria-describedby="editError ? 'file-edit-error' : undefined">
              <option :value="null">根目录</option>
              <option v-for="item in destinations" :key="item.id" :value="item.id" :disabled="item.invalid">{{ item.label }}{{ item.invalid ? '（不能移入）' : '' }}</option>
            </select>
          </label>
          <p v-if="editError" id="file-edit-error" class="field-error" role="alert">{{ editError }}</p>
          <div class="actions"><button class="primary" :disabled="busy || (editing === 'rename' ? inputName.trim() === selected.name : inputParent === selected.parent)">保存更改</button><button type="button" @click="editing = undefined">取消</button></div>
        </form>
      </aside>
    </div>
    <input ref="fileInput" type="file" multiple hidden @change="pick" />
    <input ref="directoryInput" type="file" webkitdirectory multiple hidden @change="pick" />
    <ConfirmDialog :request="confirmation" @confirm="confirmAction" @dismiss="confirmation = null" />
  </div>
</template>
