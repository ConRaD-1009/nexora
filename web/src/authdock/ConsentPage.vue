<script setup lang="ts">
/** 承载单次 OIDC 授权交互。是否已登录、可授权范围及最终跳转由服务端确认。 */

import { nextTick, onMounted, ref } from 'vue'
import { api, ApiError } from '../api'
import AuthFlow from '../account/AuthFlow.vue'
import AppShell from '../ui/AppShell.vue'
import PageHeader from '../ui/PageHeader.vue'
import TaskFeedback from '../ui/TaskFeedback.vue'
import UiIcon from '../ui/UiIcon.vue'

type Request = { application:string; profile:boolean; user:{id:number;name:string}|null }
const interaction = 'authdock/interaction/' + encodeURIComponent(location.pathname.split('/').at(-1) ?? '')
const consent = ref<Request>()
const busy = ref(true)
const signIn = ref(false)
const notice = ref('')
const problem = ref('')
const descriptions: Record<string, {title:string; description:string}> = {
  openid:{title:'账号标识',description:'让应用知道这次登录的是同一个 Nexora 账号，不包含密码。'},
  profile:{title:'账户显示名称',description:'让应用在自己的界面中显示你的 Nexora 用户名。'},
}

async function prepare() {
  busy.value = true
  consent.value = undefined
  signIn.value = false
  problem.value = ''
  try {
    const value = await api<Request>(interaction)
    if (value.user) consent.value = value
    else signIn.value = true
  } catch (issue) {
    if (issue instanceof ApiError && issue.status === 401) signIn.value = true
    else problem.value = issue instanceof Error ? issue.message : '无法加载授权请求。'
  } finally {
    busy.value = false
    await nextTick()
    document.querySelector<HTMLElement>('[data-page-title]')?.focus()
  }
}

// 仅按服务端返回的跳转结果离开授权页，浏览器不自行拼接回调。
async function decide(allow: boolean) {
  if (!consent.value || busy.value) return
  busy.value = true
  try {
    const result = await api<{redirect:string}>(interaction, 'POST', { allow, user_id: consent.value.user?.id })
    const target = new URL(result.redirect)
    if (target.protocol !== 'https:' && !(target.protocol === 'http:' && ['localhost','127.0.0.1','[::1]'].includes(target.hostname))) throw Error('回调地址无效。')
    location.replace(target.href)
  } catch (issue) {
    if (issue instanceof ApiError && issue.status === 401) {
      consent.value = undefined
      notice.value = '登录已过期。重新登录后可再次确认授权。'
      signIn.value = true
    } else {
      consent.value = undefined
      problem.value = issue instanceof Error ? issue.message : '无法完成授权。'
    }
    busy.value = false
    await nextTick()
    document.querySelector<HTMLElement>('[data-page-title]')?.focus()
  }
}

onMounted(() => void prepare())
</script>

<template>
  <AppShell :authenticated="false" :groups="[]" current="" title="应用登录">
    <AuthFlow v-if="signIn" :setup="false" :notice="notice || '请登录 Nexora，再确认应用请求。'" @authenticated="prepare" />
    <section v-else class="panel consent-panel">
      <PageHeader :pending="busy" :title="consent ? '确认应用授权' : problem ? '无法继续授权' : '正在获取授权请求'" />
      <template v-if="consent">
        <div class="consent-client">
          <span class="card-symbol"><UiIcon name="apps" /></span>
          <div class="collection-name"><strong>{{ consent.application }}</strong><small>登录账号 · {{ consent.user?.name }}</small></div>
        </div>
        <p>此应用请求读取以下信息</p>
        <dl class="consent-scopes">
          <div v-for="scope in (consent.profile ? ['openid','profile'] : ['openid'])" :key="scope">
            <dt class="icon-heading"><UiIcon name="check" />{{ descriptions[scope]?.title }}</dt>
            <dd>{{ descriptions[scope]?.description }}</dd>
          </div>
        </dl>
        <div class="actions"><button class="primary" :disabled="busy" @click="decide(true)">允许并继续</button><button :disabled="busy" @click="decide(false)">拒绝</button></div>
      </template>
      <template v-else-if="problem">
        <TaskFeedback :message="problem" tone="error" />
        <a class="button-link" href="/">返回 Nexora 工作台</a>
      </template>
    </section>
  </AppShell>
</template>
