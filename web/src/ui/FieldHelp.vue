<script setup lang="ts">
/** 提供可悬停、可聚焦、可触摸的字段提示，并将提示限制在可视区域内。 */

import { nextTick, onBeforeUnmount, onMounted, ref, useId } from 'vue'
import UiIcon from './UiIcon.vue'

defineProps<{ label: string; text: string }>()
const id = useId()
const root = ref<HTMLElement>()
const button = ref<HTMLButtonElement>()
const tip = ref<HTMLElement>()
const open = ref(false)
const positioned = ref(false)
const x = ref(0)
const y = ref(0)
let timer: ReturnType<typeof setTimeout> | undefined
let keyboardFocus = false
let pinned = false

// 空间不足时把提示移到锚点上方，并约束坐标以避免越过视口边缘。
function position() {
  if (!open.value || !button.value || !tip.value) return
  const anchor = button.value.getBoundingClientRect()
  const rect = tip.value.getBoundingClientRect()
  const width = document.documentElement.clientWidth
  const height = document.documentElement.clientHeight
  const gap = 4
  const inset = 8
  x.value = Math.max(inset, Math.min(anchor.left, width - rect.width - inset))
  const below = anchor.bottom + gap
  y.value = Math.max(inset, Math.min(
    below + rect.height <= height - inset ? below : anchor.top - rect.height - gap,
    height - rect.height - inset,
  ))
  positioned.value = true
}

async function show() {
  clearTimeout(timer)
  open.value = true
  await nextTick()
  position()
}

function close() {
  clearTimeout(timer)
  open.value = false
  pinned = false
}

function enter(event: PointerEvent) {
  if (event.pointerType !== 'mouse') return
  clearTimeout(timer)
  if (!open.value) timer = setTimeout(() => void show(), 250)
}

function leave(event: PointerEvent) {
  if (event.pointerType !== 'mouse') return
  clearTimeout(timer)
  if (!keyboardFocus && !pinned) timer = setTimeout(close, 140)
}

function focus(event: FocusEvent) {
  keyboardFocus = (event.currentTarget as HTMLElement).matches(':focus-visible')
  if (keyboardFocus) void show()
}

function blur() {
  keyboardFocus = false
  close()
}

function toggle(event: MouseEvent) {
  if (event.detail === 0 || pinned) {
    if (open.value) close()
    else void show()
  } else {
    pinned = true
    void show()
  }
}

function outside(event: PointerEvent) {
  if (!root.value?.contains(event.target as Node)) close()
}

function escape(event: KeyboardEvent) {
  if (event.key !== 'Escape' || !open.value) return
  event.preventDefault()
  event.stopPropagation()
  close()
}

onMounted(() => {
  document.addEventListener('pointerdown', outside, true)
  document.addEventListener('keydown', escape, true)
  window.addEventListener('resize', position)
  window.addEventListener('scroll', position, true)
})
onBeforeUnmount(() => {
  clearTimeout(timer)
  document.removeEventListener('pointerdown', outside, true)
  document.removeEventListener('keydown', escape, true)
  window.removeEventListener('resize', position)
  window.removeEventListener('scroll', position, true)
})
</script>

<template>
  <span ref="root" class="field-help" @pointerenter="enter" @pointerleave="leave">
    <button ref="button" type="button" class="icon-button field-help-button" :aria-label="label"
      :aria-describedby="id" @focus="focus" @blur="blur" @click="toggle">
      <UiIcon name="question" />
    </button>
    <Transition name="field-tip">
      <span v-show="open" :id="id" ref="tip" role="tooltip" :aria-hidden="!open" class="field-tooltip"
        :class="{ 'is-positioned': positioned }" :style="{ left: x + 'px', top: y + 'px' }">{{ text }}</span>
    </Transition>
  </span>
</template>
