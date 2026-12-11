<script setup lang="ts">
/** 提供行内操作菜单，统一处理外部点击、焦点移出和键盘关闭。 */

import { nextTick, onBeforeUnmount, ref, useId, watch } from 'vue'
import UiIcon from './UiIcon.vue'

defineProps<{ label: string; icon?: string; primary?: boolean; iconOnly?: boolean }>()
const id = useId()
const host = ref<HTMLElement>()
const trigger = ref<HTMLButtonElement>()
const open = ref(false)

function close(restore = false) {
  open.value = false
  if (restore) trigger.value?.focus()
}
async function toggle() {
  if (open.value) { close(true); return }
  open.value = true
  await nextTick()
  host.value?.querySelector<HTMLElement>('.action-popup :is(button:not(:disabled), a)')?.focus()
}
function outside(event: PointerEvent) {
  if (!host.value?.contains(event.target as Node)) close()
}
function focusOutside(event: FocusEvent) {
  if (!host.value?.contains(event.relatedTarget as Node) && open.value) close()
}
watch(open, (value) => {
  if (value) document.addEventListener('pointerdown', outside, true)
  else document.removeEventListener('pointerdown', outside, true)
})
onBeforeUnmount(() => document.removeEventListener('pointerdown', outside, true))
</script>

<template>
  <div ref="host" class="action-menu" @focusout="focusOutside" @keydown.esc.stop="close(true)">
    <button ref="trigger" type="button" :class="{ primary, 'icon-button':iconOnly }" :aria-label="label"
      :aria-expanded="open" :aria-controls="id" @click="toggle">
      <UiIcon v-if="icon" :name="icon" />
      <span v-if="!iconOnly">{{ label }}</span>
      <UiIcon v-if="!iconOnly" name="down" />
    </button>
    <Transition name="action-popup">
      <div v-if="open" :id="id" class="action-popup" @click="close(true)"><slot /></div>
    </Transition>
  </div>
</template>
