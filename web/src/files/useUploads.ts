/** 维护 FileDock 的串行上传队列、目录解析、传输进度及重试。 */

import { computed, onBeforeUnmount, reactive, ref, shallowReactive } from 'vue'
import { ApiError } from '../api'
import { listFiles, newFolder } from './types'

export type Selected = { file: File; path: string }
// 传输结束进入提交阶段，收到服务端保存确认后才标记为已保存。
type Phase = 'queued' | 'preparing' | 'sending' | 'committing' | 'saved' | 'cancelled' | 'failed'
export type Upload = {
  id: number; file?: File; path: string; parent: string | null; size: number
  sent: number; phase: Phase; error: string; controller?: AbortController
}

// XHR 提供上传进度和中断事件；连接丢失时不猜测服务端是否已落盘。
function send(file: File, name: string, parent: string | null, task: Upload, signal: AbortSignal) {
  return new Promise<void>((resolve, reject) => {
    if (signal.aborted) return reject(new DOMException('Cancelled', 'AbortError'))
    const url = new URL('/api/files/upload', location.origin)
    url.searchParams.set('name', name)
    if (parent) url.searchParams.set('parent', parent)
    const xhr = new XMLHttpRequest()
    xhr.open('POST', url)
    xhr.responseType = 'json'
    xhr.timeout = 330_000
    xhr.upload.onprogress = (event) => { task.sent = Math.min(task.size, event.loaded) }
    xhr.upload.onload = () => {
      task.sent = task.size
      task.phase = 'committing'
    }
    xhr.onload = () => {
      if (xhr.status >= 200 && xhr.status < 300 && typeof xhr.response?.id === 'string') resolve()
      else reject(new Error(xhr.response?.error || `未能确认保存结果（${xhr.status}）。请先刷新目录再重试。`))
    }
    xhr.onerror = () => reject(new Error('连接中断，无法确认是否保存。恢复连接后请先刷新目录。'))
    xhr.ontimeout = () => reject(new Error('等待服务端超时。请刷新目录以确认保存结果。'))
    xhr.onabort = () => reject(new DOMException('Cancelled', 'AbortError'))
    const abort = () => xhr.abort()
    signal.addEventListener('abort', abort, { once:true })
    xhr.onloadend = () => signal.removeEventListener('abort', abort)
    xhr.send(file)
  })
}

export function useUploads(afterBatch: () => Promise<void>) {
  const items = shallowReactive<Upload[]>([])
  const processing = ref(false)
  const results = computed(() => ({
    saved: items.filter(item => item.phase === 'saved').length,
    failed: items.filter(item => item.phase === 'failed').length,
    cancelled: items.filter(item => item.phase === 'cancelled').length,
  }))
  let sequence = 0
  let disposed = false
  const directories = new Map<string, string>()

  // 逐层解析上传路径；创建冲突时重新查找，确认同名条目是可复用目录。
  async function targetFolder(parts: string[], parent: string | null, signal: AbortSignal) {
    for (const part of parts) {
      signal.throwIfAborted()
      const key = JSON.stringify([parent, part])
      let next = directories.get(key)
      if (!next) {
        const lookup = async () => (await listFiles(parent)).entries.find(e => e.directory && e.name === part)?.id
        next = await lookup()
        if (!next) {
          try { next = (await newFolder(part, parent)).id }
          catch (error) {
            if (!(error instanceof ApiError) || error.status !== 409) throw error
            next = await lookup()
            if (!next) throw new Error(`无法创建目录「${part}」：同名文件已存在。`)
          }
        }
        directories.set(key, next)
      }
      parent = next
    }
    return parent
  }

  // 串行处理文件。批次结束先刷新目录，再处理此期间新入队的文件。
  async function process() {
    if (processing.value || disposed) return
    processing.value = true
    directories.clear()
    try {
      let task: Upload | undefined
      while (!disposed && (task = items.find(item => item.phase === 'queued'))) {
        const file = task.file
        if (!file) continue
        const controller = new AbortController()
        task.controller = controller
        task.phase = 'preparing'
        const parts = task.path.split('/')
        const name = parts.pop() || file.name
        try {
          const target = await targetFolder(parts, task.parent, controller.signal)
          controller.signal.throwIfAborted()
          task.phase = 'sending'
          await send(file, name, target, task, controller.signal)
          task.phase = 'saved'
          task.file = undefined
        } catch (reason) {
          task.phase = controller.signal.aborted ? 'cancelled' : 'failed'
          task.error = task.phase === 'cancelled' ? '发送已取消。' : reason instanceof Error ? reason.message : '上传失败。'
        } finally { task.controller = undefined }
      }
    } finally {
      if (!disposed) await afterBatch()
      processing.value = false
      if (!disposed && items.some(item => item.phase === 'queued')) void process()
    }
  }

  function enqueue(files: Selected[], parent: string | null, limit: number) {
    for (const { file, path } of files) {
      const oversize = file.size > limit
      items.push(reactive({
        id: ++sequence, file: oversize ? undefined : file, path, parent, size:file.size, sent:0,
        phase: oversize ? 'failed' : 'queued', error: oversize ? '超过单文件上限。' : '',
      }))
    }
    if (items.some(item => item.phase === 'queued')) void process()
  }

  // 仅取消排队、准备与发送阶段，不把已进入提交阶段的请求误标为取消。
  function cancel(task: Upload) {
    if (task.phase === 'queued') {
      task.phase = 'cancelled'
      task.error = '发送前已取消。'
    } else if (task.phase === 'preparing' || task.phase === 'sending') task.controller?.abort()
  }

  function retry(task: Upload) {
    if (!task.file || !['failed', 'cancelled'].includes(task.phase)) return
    task.phase = 'queued'
    task.error = ''
    task.sent = 0
    void process()
  }

  function clear() {
    if (!processing.value) items.splice(0)
  }

  onBeforeUnmount(() => {
    disposed = true
    for (const task of items) cancel(task)
  })
  return { items, processing, results, enqueue, cancel, retry, clear }
}

/** 递归保留拖放目录的相对路径；不支持目录读取的浏览器退回普通文件。 */
export async function droppedFiles(transfer: DataTransfer): Promise<Selected[]> {
  const tasks = Array.from(transfer.items, item => ({ entry: item.webkitGetAsEntry?.(), file: item.getAsFile() }))
  if (!tasks.length) return Array.from(transfer.files, file => ({ file, path:file.name }))
  async function visit(entry: FileSystemEntry, prefix = ''): Promise<Selected[]> {
    if (entry.isFile) {
      const file = await new Promise<File>((resolve, reject) => (entry as FileSystemFileEntry).file(resolve, reject))
      return [{ file, path:prefix + file.name }]
    }
    if (!entry.isDirectory) return []
    const reader = (entry as FileSystemDirectoryEntry).createReader()
    const found: Selected[] = []
    for (;;) {
      const batch = await new Promise<FileSystemEntry[]>((resolve, reject) => reader.readEntries(resolve, reject))
      if (!batch.length) return found
      for (const child of batch) found.push(...await visit(child, prefix + entry.name + '/'))
    }
  }
  const found: Selected[] = []
  for (const {entry, file} of tasks) {
    if (entry) found.push(...await visit(entry))
    else if (file) found.push({file, path:file.name})
  }
  return found
}
