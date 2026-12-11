<script setup lang="ts">
import {onMounted,onUnmounted,reactive,ref} from 'vue'
import {api} from './api'
const names = ['bark','webhook','smtp'] as const
type Name = typeof names[number]
type Channel = {name:Name;enabled:boolean;file_saved:boolean;auth_granted:boolean}
type Delivery = {id:number;channel:Name;test:boolean;status:string;attempts:number;next_at:number;event:string}
const labels = {bark:'Bark',webhook:'HTTPS Webhook',smtp:'SMTP'}
const descriptions:Record<string,string> = {pending:'待发送',accepted:'通道已接受',failed:'失败',cancelled:'已取消'}
function blank() {return {enabled:false,file_saved:false,auth_granted:false,replace:false,url:'',token:'',device_key:'',host:'',port:465,username:'',password:'',from:'',to:''}}
const form = reactive({bark:blank(),webhook:blank(),smtp:blank()})
const channels = ref<Channel[]>([])
const deliveries = ref<Delivery[]>([])
const error=ref('')
const message=ref('')
const busy=ref(false)
let refresh:number|undefined
async function load(sync=false) {
  const data = await api<{channels:Channel[];deliveries:Delivery[]}>('system/notifications')
  channels.value=data.channels; deliveries.value=data.deliveries
  if(sync) for (const name of names) {
    const saved=channels.value.find(c=>c.name===name)
    Object.assign(form[name],blank(),{enabled:saved?.enabled||false,file_saved:saved?.file_saved||false,auth_granted:saved?.auth_granted||false})
  }
}
async function run(job:()=>Promise<void>) {
  if(busy.value)return
  busy.value=true;error.value='';message.value=''
  try {await job()} catch(e) {error.value=(e as Error).message} finally {busy.value=false}
}
async function save(name:Name,clear=false) {
  if(clear&&!confirm('清除该通道的配置并取消待发送投递？'))return
  const f=form[name]
  const config=clear||!f.replace ? undefined : name==='smtp'
    ? {kind:name,host:f.host,port:f.port,username:f.username,password:f.password,from:f.from,to:f.to}
    : {kind:name,url:f.url,...(name==='webhook' ? {token:f.token||null} : {device_key:f.device_key})}
  await api('system/notifications/'+name,'PUT',{enabled:!clear&&f.enabled,file_saved:!clear&&f.file_saved,auth_granted:!clear&&f.auth_granted,clear,config})
  await load()
  Object.assign(f,blank(),{enabled:!clear&&f.enabled,file_saved:!clear&&f.file_saved,auth_granted:!clear&&f.auth_granted})
  message.value=clear ? '配置已清除。' : '设置已保存。'
}
async function test(name:Name) {
  await api('system/notifications/'+name+'/test','POST')
  await load()
  message.value='测试已入队，请查看投递记录。'
}
onMounted(()=>{void run(()=>load(true));refresh=window.setInterval(()=>{if(!busy.value)void load().catch(()=>{})},5000)})
onUnmounted(()=>window.clearInterval(refresh))
</script>

<template>
  <div class="stack">
    <p v-if="error" class="error" role="alert">{{ error }}</p><p v-if="message" class="message" role="status">{{ message }}</p>
    <section v-for="name in names" :key="name" class="panel">
      <div class="split"><h2>{{ labels[name] }}</h2><small>{{ channels.some(c=>c.name===name) ? '已配置' : '未配置' }}</small></div>
      <form @submit.prevent="run(()=>save(name))">
        <div class="actions">
          <label class="check"><input v-model="form[name].enabled" type="checkbox" />启用通道</label>
          <label class="check"><input v-model="form[name].file_saved" type="checkbox" />FileDock 文件保存成功</label>
          <label class="check"><input v-model="form[name].auth_granted" type="checkbox" />AuthDock 交互式授权成功</label>
          <label class="check"><input v-model="form[name].replace" type="checkbox" />输入或替换配置</label>
        </div>
        <template v-if="form[name].replace">
          <template v-if="name==='smtp'">
            <label>SMTP 主机<input v-model="form[name].host" required placeholder="smtp.example.com" /></label>
            <label>端口（465 为隐式 TLS，其他端口要求 STARTTLS）<input v-model.number="form[name].port" required type="number" min="1" max="65535" /></label>
            <label>SMTP 用户名<input v-model="form[name].username" autocomplete="off" /></label>
            <label>SMTP 密码<input v-model="form[name].password" type="password" autocomplete="new-password" /></label>
            <label>发件人<input v-model="form[name].from" type="email" required /></label>
            <label>收件人<input v-model="form[name].to" type="email" required /></label>
          </template>
          <template v-else>
            <label>{{ name==='bark' ? 'Bark HTTPS 推送地址（/push）' : 'Webhook HTTPS 地址' }}<input v-model="form[name].url" type="password" autocomplete="new-password" required /></label>
            <label v-if="name==='bark'">Bark 设备密钥<input v-model="form[name].device_key" type="password" autocomplete="new-password" required /></label>
            <label v-if="name==='webhook'">Bearer 令牌（可选）<input v-model="form[name].token" type="password" autocomplete="new-password" /></label>
          </template>
        </template>
        <div class="actions">
          <button class="primary" :disabled="busy">保存</button>
          <button type="button" :disabled="busy || !channels.some(c=>c.name===name && c.enabled)" @click="run(()=>test(name))">测试发送</button>
          <button type="button" class="danger" :disabled="busy || !channels.some(c=>c.name===name)" @click="run(()=>save(name,true))">清除配置</button>
        </div>
      </form>
    </section>
    <section class="panel">
      <h2>最近投递</h2><p>通道接受不代表设备或邮箱已经收到。</p>
      <button :disabled="busy" @click="run(()=>load())">刷新记录</button>
      <p v-if="!deliveries.length">还没有投递记录。</p>
      <ul class="rows"><li v-for="d in deliveries" :key="d.id">
        <strong>{{labels[d.channel]}} · {{d.test ? '测试' : d.event==='auth_granted' ? '应用授权' : '文件保存'}}</strong>
        <span>{{ descriptions[d.status] ?? d.status }} · 尝试 {{d.attempts}} 次</span>
        <button v-if="d.status==='failed'" :disabled="busy || !channels.some(c=>c.name===d.channel&&c.enabled)" @click="run(async()=>{await api('system/notifications/deliveries/'+d.id+'/retry','POST');await load()})">重试</button>
      </li></ul>
    </section>
  </div>
</template>
