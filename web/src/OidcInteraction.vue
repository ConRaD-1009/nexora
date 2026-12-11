<script setup lang="ts">
import {onMounted,ref} from 'vue'
import {api,loginPasskey} from './api'
import logo from './assets/brand/nexora-mark.svg'

const id=location.pathname.split('/').at(-1) || ''
const base='authdock/interaction/'+encodeURIComponent(id)
type Interaction={application:string;destination:string;profile:boolean;user:{id:number;name:string}|null}

const info=ref<Interaction>()
const form=ref({name:'',password:'',code:''})
const busy=ref(false)
const error=ref('')

async function run(job:()=>Promise<void>){
  if(busy.value)return
  error.value='';busy.value=true
  try{await job()}catch(e){error.value=(e as Error).message}finally{busy.value=false}
}
async function load(){info.value=await api<Interaction>(base)}
async function login(passkey=false){
  if(passkey)await loginPasskey(form.value.name)
  else await api('account/login','POST',form.value)
  form.value={name:'',password:'',code:''}
  await load()
}
async function logout(){
  await api('account/logout','POST')
  await load()
}
async function decide(allow:boolean){
  const {redirect}=await api<{redirect:string}>(base,'POST',{allow,user_id:info.value?.user?.id})
  location.assign(redirect)
}
onMounted(()=>run(load))
</script>

<template>
  <main>
    <section class="panel auth">
      <div class="brand"><img :src="logo" alt="" /> Nexora</div>
      <p class="eyebrow">AUTHDOCK · 应用登录</p>
      <p v-if="error" role="alert" class="error">{{error}}</p>
      <template v-if="info">
        <h1>登录到 {{info.application}}</h1>
        <p>应用将把你带回 <strong>{{info.destination}}</strong>。</p>
        <template v-if="info.user">
          <p>当前账户为 <strong>{{info.user.name}}</strong>。同意后，应用将获得发给该应用的账户标识<span v-if="info.profile">和你的用户名</span>。</p>
          <div class="actions">
            <button :disabled="busy" class="primary" @click="run(()=>decide(true))">同意并继续</button>
            <button :disabled="busy" @click="run(logout)">切换 Nexora 账户</button>
          </div>
        </template>
        <template v-else>
          <p>先登录 Nexora，再确认是否授权给这个应用。</p>
          <form @submit.prevent="run(()=>login())">
            <label>用户名<input v-model="form.name" autocomplete="username" required /></label>
            <label>密码<input v-model="form.password" type="password" autocomplete="current-password" required /></label>
            <label>二步验证码或恢复码（如已启用）<input v-model="form.code" autocomplete="one-time-code" /></label>
            <button :disabled="busy" class="primary">登录 Nexora</button>
          </form>
          <button :disabled="!form.name||busy" @click="run(()=>login(true))">使用通行密钥</button>
        </template>
        <p><button :disabled="busy" @click="run(()=>decide(false))">拒绝授权</button></p>
      </template>
      <a v-else-if="!busy" href="/">返回工作台</a>
    </section>
  </main>
</template>
