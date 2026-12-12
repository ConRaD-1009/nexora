<script setup lang="ts">
/** 显示本人已授权的外部应用；只有个人账户入口提供自助撤销操作。 */

import { computed, onMounted, ref } from 'vue'
import { api } from '../api'
import ConfirmDialog from '../ui/ConfirmDialog.vue'
import type { Confirmation } from '../ui/ConfirmDialog.vue'
import CollectionPanel from '../ui/CollectionPanel.vue'
import UiIcon from '../ui/UiIcon.vue'
import LoadingStatus from '../ui/LoadingStatus.vue'
import TaskFeedback from '../ui/TaskFeedback.vue'

const props = defineProps<{ personal?:boolean }>()

type Grant = {id:string; name:string; profile:boolean}
const grants=ref<Grant[]>()
const query=ref('')
const matches=computed(() => grants.value?.filter(item => item.name.toLowerCase().includes(query.value.trim().toLowerCase())) ?? [])
const error=ref('')
const confirmation=ref<(Confirmation & {id:string}) | null>(null)
async function load() {
  error.value = ''
  try {
    grants.value=(await api<{grants:Grant[]}>('authdock/grants')).grants
  } catch (reason) { error.value=reason instanceof Error ? reason.message : '获取授权失败。' }
}
async function revoke() {
  if (!props.personal || !confirmation.value) return
  const id=confirmation.value.id
  confirmation.value=null
  try { await api('account/authdock-grants/'+id,'DELETE'); await load() }
  catch (reason) { error.value=reason instanceof Error ? reason.message : '撤销授权失败。' }
}
onMounted(load)
</script>
<template>
  <div>
    <TaskFeedback :message="error" tone="error" />
    <button v-if="error" type="button" @click="load">重新获取</button>
    <LoadingStatus v-else-if="!grants">正在获取已授权应用…</LoadingStatus>
    <CollectionPanel v-if="grants" v-model="query" kind="apps" label="已授权应用" search="搜索已授权应用"
      :count="matches.length" :total="grants.length" empty-text="尚未授权外部应用。">
      <template #empty-action><small>从外部应用登录并确认授权后，应用会显示在这里。</small></template>
      <li v-for="item in matches" :key="item.id">
        <span class="card-symbol"><UiIcon name="apps" /></span>
        <div class="collection-name"><strong>{{ item.name }}</strong><small>授权范围 · {{ item.profile ? '账号标识、显示名称' : '账号标识' }}</small></div>
        <div v-if="personal" class="actions"><button type="button" class="danger" @click="confirmation={id:item.id,title:'撤销「'+item.name+'」的授权？',detail:'该应用的访问将失效，再次登录需重新授权。',action:'撤销授权'}">撤销授权</button></div>
      </li>
    </CollectionPanel>
    <ConfirmDialog v-if="personal" :request="confirmation" @confirm="revoke" @dismiss="confirmation=null" />
  </div>
</template>
