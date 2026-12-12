<script setup lang="ts">
/** 展示批量上传各阶段的进度和结果，并转发取消、重试和清理请求。 */

import { computed, nextTick, ref, watch } from 'vue'
import StatusBadge from '../ui/StatusBadge.vue'
import { displaySize } from './types'
import type { Upload } from './useUploads'

const props = defineProps<{
  items: Upload[]; processing: boolean; results: { saved:number; failed:number; cancelled:number }
}>()
defineEmits<{ cancel:[item:Upload]; retry:[item:Upload]; clear:[] }>()
const errorsOnly = ref(false)
const title = ref<HTMLElement>()
// 阶段变化导致操作按钮消失时，把焦点留在原上传条目或队列标题上。
watch(() => props.items.map(item => item.phase), async () => {
  const active = document.activeElement
  if (!(active instanceof HTMLElement)) return
  const row = active.closest<HTMLElement>('.upload-row')
  if (!row || active === row) return
  await nextTick()
  if (!active.isConnected && document.activeElement === document.body) {
    (row.isConnected ? row : title.value)?.focus({ preventScroll:true })
  }
})
watch(() => props.items.length, (count) => { if (count === 0) errorsOnly.value = false })
const shown = computed(() => errorsOnly.value && props.results.failed ? props.items.filter(item => item.phase === 'failed') : props.items)
const phases = {
  queued:'等待上传', preparing:'正在准备目录', sending:'正在传输', committing:'等待服务端保存',
  saved:'已保存', cancelled:'已取消', failed:'失败',
}
</script>

<template>
  <section v-if="items.length" class="panel upload-queue">
    <div class="split">
      <div><h2 ref="title" tabindex="-1">上传队列</h2>
        <p role="status" class="muted">{{ items.length }} 个文件中已保存 {{ results.saved }} 个，{{ results.failed }} 个失败<span v-if="results.cancelled">，{{ results.cancelled }} 个已取消</span>。</p>
      </div>
      <div class="actions">
        <button v-if="results.failed" type="button" @click="errorsOnly = !errorsOnly">{{ errorsOnly ? '显示全部文件' : '只看失败文件' }}</button>
        <button type="button" :disabled="processing" @click="$emit('clear')">清除队列</button>
      </div>
    </div>
    <ul class="rows" aria-label="上传文件">
      <li v-for="item in shown" :key="item.id" tabindex="-1" class="upload-row">
        <div class="upload-ident">
          <strong>{{ item.path }}</strong>
          <small class="data-number">{{ displaySize(item.size) }}<span v-if="item.phase === 'sending'"> · {{ displaySize(item.sent) }} 已传输</span></small>
          <progress v-if="item.phase === 'sending' && item.size > 0" :value="item.sent" :max="item.size" :aria-label="item.path + ' 上传进度'" />
          <p v-if="item.error" class="field-error">{{ item.error }}</p>
        </div>
        <div class="actions">
          <StatusBadge :pending="item.phase === 'preparing' || item.phase === 'committing'"
            :tone="item.phase === 'saved' ? 'success' : item.phase === 'failed' ? 'error' : item.phase === 'committing' ? 'info' : 'neutral'">{{ phases[item.phase] }}</StatusBadge>
          <button v-if="['queued', 'preparing', 'sending'].includes(item.phase)" type="button" :aria-label="'取消上传 ' + item.path" @click="$emit('cancel', item)">取消</button>
          <button v-if="item.file && ['failed', 'cancelled'].includes(item.phase)" type="button" :aria-label="'重试 ' + item.path" @click="$emit('retry', item)">重试</button>
        </div>
      </li>
    </ul>
  </section>
</template>
