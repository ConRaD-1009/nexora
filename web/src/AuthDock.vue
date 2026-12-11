<script setup lang="ts">
import {onMounted,ref} from 'vue'
import {api} from './api'

const props=defineProps<{admin:boolean}>()
type Client={id:string;name:string;enabled:boolean;confidential:boolean;redirect_uris:string[]}
type Grant<T>={id:T;name:string;profile:boolean}
type Credentials={client_id:string;client_secret:string|null}

const clients=ref<Client[]>([])
const myGrants=ref<Grant<string>[]>([])
const grants=ref<Grant<number>[]>([])
const selected=ref<Client>()
const credentials=ref<Credentials>()
const form=ref({name:'',redirects:'',confidential:true})
const error=ref('')
const busy=ref(false)
const issuer=location.origin

async function run(job:()=>Promise<void>){
  if(busy.value)return
  busy.value=true;error.value=''
  try{await job()}catch(e){error.value=(e as Error).message}finally{busy.value=false}
}
async function load(){
  myGrants.value=(await api<{grants:Grant<string>[]}>('authdock/grants')).grants
  if(props.admin)clients.value=(await api<{clients:Client[]}>('authdock/clients')).clients
}
async function create(){
  credentials.value=undefined
  credentials.value=await api<Credentials>('authdock/clients','POST',{
    name:form.value.name,confidential:form.value.confidential,
    redirect_uris:form.value.redirects.split(/\r?\n/).map(x=>x.trim()).filter(Boolean)
  })
  form.value={name:'',redirects:'',confidential:true}
  await load()
}
async function rotate(client:Client){
  if(!confirm('轮换密钥会让旧密钥、未兑换的授权码和访问令牌失效。继续吗？'))return
  credentials.value=undefined
  credentials.value=await api<Credentials>('authdock/clients/'+client.id+'/rotate','POST')
}
async function status(client:Client){
  if(client.enabled&&!confirm('停用应用将撤销其所有授权。继续吗？'))return
  await api('authdock/clients/'+client.id,'POST',{enabled:!client.enabled})
  if(selected.value?.id===client.id){selected.value=undefined;grants.value=[]}
  await load()
}
async function view(client:Client){
  const data=await api<{grants:Grant<number>[]}>('authdock/clients/'+client.id+'/grants')
  selected.value=client;grants.value=data.grants
}
async function revoke(client:Client,g:Grant<number>){
  if(!confirm(`撤销 ${g.name} 对「${client.name}」的授权？`))return
  await api('authdock/clients/'+client.id+'/grants/'+g.id,'DELETE')
  await view(client)
  await load()
}
async function revokeMine(g:Grant<string>){
  if(!confirm(`撤销你对「${g.name}」的授权？`))return
  await api('authdock/grants/'+g.id,'DELETE')
  if(selected.value?.id===g.id)await view(selected.value)
  await load()
}
onMounted(()=>run(load))
</script>

<template>
  <div class="stack">
    <p role="alert" v-if="error" class="error">{{error}}</p>
    <template v-if="admin">
      <section class="panel">
        <h2>注册 OIDC 应用</h2>
        <p>Issuer 为 <code>{{issuer}}</code>。客户端必须使用授权码流程和 PKCE S256。</p>
        <a href="/.well-known/openid-configuration" target="_blank" rel="noopener noreferrer">查看 OIDC 发现文档</a>
        <form @submit.prevent="run(create)">
          <label>应用名称<input required v-model="form.name" maxlength="160" /></label>
          <label>回调地址（每行一个，按完整地址匹配）<textarea required v-model="form.redirects" rows="3" placeholder="https://app.example.com/oidc/callback" /></label>
          <label class="check"><input v-model="form.confidential" type="checkbox" />机密客户端（服务端安全保存密钥）</label>
          <button class="primary" :disabled="busy">注册应用</button>
        </form>
        <div v-if="credentials" class="message" role="status">
          <p>{{credentials.client_secret ? '请立即保存密钥。它不会再次显示。' : '客户端已创建。公开客户端没有密钥。'}}</p>
          <label>Client ID<input readonly :value="credentials.client_id" @focus="($event.target as HTMLInputElement).select()" /></label>
          <label v-if="credentials.client_secret">Client Secret<input readonly :value="credentials.client_secret" @focus="($event.target as HTMLInputElement).select()" /></label>
          <button type="button" @click="credentials=undefined">收起凭据</button>
        </div>
      </section>
      <section class="panel">
        <h2>已注册应用</h2>
        <p v-if="!clients.length">还没有注册应用。</p>
        <div v-for="c in clients" :key="c.id" class="oidc-entry">
          <div class="split">
            <strong>{{c.name}} · {{c.enabled ? '已启用' : '已停用'}}</strong>
            <div class="actions">
              <button :disabled="busy" @click="run(()=>view(c))">查看授权</button>
              <button :disabled="busy" v-if="c.confidential" @click="run(()=>rotate(c))">轮换密钥</button>
              <button :disabled="busy" @click="run(()=>status(c))">{{c.enabled ? '停用' : '重新启用'}}</button>
            </div>
          </div>
          <small>{{c.confidential ? '机密客户端' : '公开客户端'}}</small>
          <div><code>{{c.id}}</code></div>
          <ul><li v-for="uri in c.redirect_uris" :key="uri">{{uri}}</li></ul>
        </div>
      </section>
      <section class="panel" v-if="selected">
        <div class="split"><h2>「{{selected.name}}」的授权</h2><button @click="selected=undefined">关闭</button></div>
        <p v-if="!grants.length">此应用没有用户授权。</p>
        <ul class="rows"><li v-for="g in grants" :key="g.id">
          <strong>{{g.name}}</strong><span>{{g.profile ? '账户标识及用户名' : '账户标识'}}</span>
          <button class="danger" :disabled="busy" @click="run(()=>revoke(selected!,g))">撤销</button>
        </li></ul>
      </section>
    </template>
    <section class="panel">
      <h2>我已授权的应用</h2>
      <p v-if="!myGrants.length">你还没有授权任何外部应用。</p>
      <ul class="rows"><li v-for="g in myGrants" :key="g.id">
        <strong>{{g.name}}</strong><span>{{g.profile ? '账户标识及用户名' : '账户标识'}}</span>
        <button class="danger" :disabled="busy" @click="run(()=>revokeMine(g))">撤销我的授权</button>
      </li></ul>
    </section>
  </div>
</template>
