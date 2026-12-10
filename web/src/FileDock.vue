<script setup lang="ts">
import {computed, onMounted, ref} from 'vue'
import {api} from './api'

type Entry = {id:string; parent:string|null; name:string; directory:boolean; bytes:number; published:boolean}
type Listing = {entries:Entry[];folders:Entry[];used:number;quota:number;limit:number;public_enabled:boolean}
const status = ref<Listing>()
const parents = ref<Entry[]>([])
const parent = computed(() => parents.value.at(-1)?.id || null)
const query = computed(() => parent.value ? '?parent='+encodeURIComponent(parent.value) : '')
const folder = ref('')
const busy = ref(false)
const error = ref('')
const notes = ref<string[]>([])
const edit = ref<Entry>()
const link = ref('')
const fileInput = ref<HTMLInputElement>()
const directoryInput = ref<HTMLInputElement>()
const mib = (n:number) => (n/1048576).toLocaleString('zh-CN',{maximumFractionDigits:2})

async function load() {status.value = await api('files'+query.value)}
async function run(job:()=>Promise<void>) {
  if (busy.value) return
  busy.value = true; error.value = ''
  try {await job()} catch(e) {error.value = (e as Error).message} finally {busy.value = false}
}
async function open(i:number,e?:Entry) {
  parents.value = parents.value.slice(0,i)
  if(e) parents.value.push(e)
  edit.value=undefined
  await load()
}
async function makeFolder(name:string, parent:string|null) {
  return api<{id:string}>('files','POST',{name,parent})
}
async function addFolder() {
  await makeFolder(folder.value,parent.value)
  folder.value=''
  await load()
}
async function upload(files:FileList|null) {
  if (!files?.length) return
  const selected = Array.from(files)
  if(fileInput.value) fileInput.value.value=''
  if(directoryInput.value) directoryInput.value.value=''
  notes.value=[]
  let success=0
  const known = new Map<string,string>()
  for (const file of selected) {
    const parts = (file.webkitRelativePath || file.name).split('/')
    const name = parts.pop()!
    let target = parent.value
    try {
      for (const part of parts) {
        const key = JSON.stringify([target,part])
        let id = known.get(key)
        if (!id) {
          const sibling = (await api<Listing>('files'+(target ? '?parent='+encodeURIComponent(target) : ''))).entries.find(e=>e.directory&&e.name===part)
          id = sibling?.id ?? (await makeFolder(part,target)).id
          known.set(key,id)
        }
        target = id
      }
      await api('files/upload?'+new URLSearchParams({name,...(target ? {parent:target} : {})}),'POST',file)
      success++
    } catch(e) {notes.value.push(`${file.webkitRelativePath || file.name} · ${(e as Error).message}`)}
  }
  notes.value.unshift(`上传成功 ${success} / ${selected.length} 个文件`)
  await load()
}
async function save(q:Entry) {
  await api('files/'+q.id,'PATCH',{name:q.name,parent:q.parent,published:q.published})
  edit.value=undefined
  await load()
}
async function remove(q:Entry) {
  if (!confirm(q.directory ? `删除目录「${q.name}」及其全部内容？` : `删除「${q.name}」？`)) return
  await api('files/'+q.id,'DELETE')
  await load()
}
async function publicToggle(enabled:boolean) {
  await api('files/settings','POST',{public_enabled:enabled})
  link.value=''
  await load()
}
async function copy(q:Entry) {
  link.value=new URL('/public/files/'+q.id,location.origin).href
  await navigator.clipboard?.writeText(link.value).catch(()=>{})
}
onMounted(()=>run(load))
</script>

<template>
  <div class="stack">
    <p v-if="error" class="error" role="alert">{{ error }}</p>
    <section v-if="status" class="panel">
      <div class="split"><div><h2>文件库</h2><p>已用 {{ mib(status.used) }} / {{ mib(status.quota) }} MiB · 单文件上限 {{ mib(status.limit) }} MiB</p></div>
        <button :disabled="busy" @click="run(()=>publicToggle(!status!.public_enabled))">{{status.public_enabled ? '关闭公开分发' : '开启公开分发'}}</button>
      </div>
      <progress :value="status.used" :max="status.quota" aria-label="文件库容量" />
      <p v-if="link"><label>公开链接<input :value="link" readonly @focus="($event.target as HTMLInputElement).select()" /></label></p>
    </section>
    <section class="panel">
      <div class="actions crumbs">
        <button :disabled="busy" @click="run(()=>open(0))">根目录</button>
        <button v-for="(p,i) in parents" :key="p.id" :disabled="busy" @click="run(()=>open(i+1))">{{ p.name }}</button>
      </div>
      <div class="actions">
        <form class="actions" @submit.prevent="run(addFolder)"><input v-model="folder" placeholder="目录名称" aria-label="目录名称" required /><button :disabled="busy">新建目录</button></form>
        <button :disabled="busy" class="primary" @click="fileInput?.click()">上传文件</button>
        <button :disabled="busy" @click="directoryInput?.click()">上传目录</button>
        <input ref="fileInput" type="file" multiple hidden @change="run(()=>upload(($event.target as HTMLInputElement).files))" />
        <input ref="directoryInput" type="file" webkitdirectory multiple hidden @change="run(()=>upload(($event.target as HTMLInputElement).files))" />
      </div>
      <ul v-if="notes.length" role="status"><li v-for="(note,i) in notes" :key="i">{{ note }}</li></ul>
      <form v-if="edit" class="edit" @submit.prevent="run(()=>save(edit!))">
        <label>名称<input v-model="edit.name" required /></label>
        <label>移动到<select v-model="edit.parent"><option :value="null">根目录</option><option v-for="p in status?.folders.filter(p=>p.id!==edit?.id)" :key="p.id" :value="p.id">{{ (p.parent ? '… / ' : '')+p.name }} · {{ p.id.slice(-6) }}</option></select></label>
        <div class="actions"><button class="primary" :disabled="busy">保存</button><button type="button" @click="edit=undefined">取消</button></div>
      </form>
      <p v-if="status && !status.entries.length">此目录为空。</p>
      <ul class="rows">
        <li v-for="entry in status?.entries" :key="entry.id">
          <button v-if="entry.directory" class="plain" :disabled="busy" @click="run(()=>open(parents.length,entry))">{{ entry.name }} /</button>
          <a v-else :href="'/api/files/'+entry.id" download>{{ entry.name }}</a>
          <small>{{entry.directory ? '目录' : entry.bytes.toLocaleString()+' 字节'}}{{entry.published ? ' · 已发布' : ''}}</small>
          <div class="actions">
            <button :disabled="busy" @click="edit={...entry}">改名 / 移动</button>
            <button v-if="!entry.directory" :disabled="busy" @click="run(()=>save({...entry,published:!entry.published}))">{{ entry.published ? '下架' : '发布' }}</button>
            <button v-if="entry.published && status?.public_enabled" @click="run(()=>copy(entry))">复制公开链接</button>
            <button class="danger" :disabled="busy" @click="run(()=>remove(entry))">删除</button>
          </div>
        </li>
      </ul>
    </section>
  </div>
</template>
