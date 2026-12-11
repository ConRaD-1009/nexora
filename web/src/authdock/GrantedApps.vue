<script setup lang="ts">
/** 显示本人已授权的外部应用；只有个人账户入口提供自助撤销操作。 */

import { onMounted, ref } from 'vue'
import { api } from '../api'
import ConfirmDialog from '../ui/ConfirmDialog.vue'
import type { Confirmation } from '../ui/ConfirmDialog.vue'
import DataList from '../ui/DataList.vue'
import TaskFeedback from '../ui/TaskFeedback.vue'

const props = defineProps<{ personal?:boolean }>()

type Grant = {id:string; name:string; profile:boolean}
const grants=ref<Grant[]>()
const error=ref('')
const confirmation=ref<(Confirmation & {id:string}) | null>(null)
async function load() {
  try {
    grants.value=(await api<{grants:Grant[]}>('authdock/grants')).grants
    error.value=''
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
  <section class="panel">
    <h2>已授权应用</h2>
    <TaskFeedback :message="error" tone="error" />
    <button v-if="error" type="button" @click="load">重新获取</button>
    <DataList v-if="grants" label="已授权应用" :empty="!grants.length" empty-text="尚未授权外部应用。">
      <li v-for="item in grants" :key="item.id">
        <strong>{{ item.name }}</strong><small>{{ item.profile ? '账号标识、显示名称' : '账号标识' }}</small>
        <div v-if="personal" class="actions"><button type="button" class="danger" @click="confirmation={id:item.id,title:'撤销「'+item.name+'」的授权？',detail:'该应用的访问将失效，再次登录需重新授权。',action:'撤销授权'}">撤销授权</button></div>
      </li>
    </DataList>
    <ConfirmDialog v-if="personal" :request="confirmation" @confirm="revoke" @dismiss="confirmation=null" />
  </section>
</template>
