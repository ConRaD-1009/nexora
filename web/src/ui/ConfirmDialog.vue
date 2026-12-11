<script setup lang="ts">
/** 展示需确认操作的对象与后果，处理模态焦点和页面滚动锁。 */

import { nextTick, onBeforeUnmount, ref, useId, watch } from 'vue'
import { setDialogScrollLock } from './dialogScroll'

export interface Confirmation { title: string; detail: string; action: string }

const props = defineProps<{ request: Confirmation | null }>()
const emit = defineEmits<{ confirm: []; dismiss: [] }>()
const dialog = ref<HTMLDialogElement>()
const cancel = ref<HTMLButtonElement>()
const id = useId()
let trigger: HTMLElement | null = null

// 等待模态内容渲染后把焦点交给取消按钮，关闭时尽量回到原触发位置。
watch(() => props.request, async (request) => {
  if (request) {
    trigger = document.activeElement instanceof HTMLElement ? document.activeElement : null
    await nextTick()
    if (!props.request || !dialog.value) return
    if (!dialog.value.open) dialog.value.showModal()
    setDialogScrollLock(dialog.value, true)
    cancel.value?.focus()
  } else {
    if (dialog.value?.open) dialog.value.close()
    if (dialog.value) setDialogScrollLock(dialog.value, false)
    const previous = trigger
    trigger = null
    await nextTick()
    if (previous?.isConnected && !previous.matches(':disabled')) previous.focus()
    else if (previous) document.querySelector<HTMLElement>('[data-page-title]')?.focus()
  }
}, { flush: 'post' })
onBeforeUnmount(() => {
  if (dialog.value?.open) dialog.value.close()
  if (dialog.value) setDialogScrollLock(dialog.value, false)
})
</script>

<template>
  <dialog ref="dialog" class="confirm-dialog overlay" :aria-labelledby="id" :aria-describedby="id + '-detail'" @cancel.prevent="emit('dismiss')">
    <template v-if="request">
      <h2 :id="id">{{ request.title }}</h2>
      <p :id="id + '-detail'">{{ request.detail }}</p>
      <div class="actions">
        <button ref="cancel" type="button" @click="emit('dismiss')">取消</button>
        <button type="button" class="danger-fill" @click="emit('confirm')">{{ request.action }}</button>
      </div>
    </template>
  </dialog>
</template>
