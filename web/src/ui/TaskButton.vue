<script setup lang="ts">
import UiSpinner from './UiSpinner.vue'

defineProps<{ pending: boolean; pendingText: string; disabled?: boolean }>()
</script>

<template>
  <button class="task-button" :aria-busy="pending" :disabled="pending || disabled">
    <span :aria-hidden="pending"><slot /></span>
    <span :aria-hidden="!pending"><UiSpinner v-if="pending" /><span v-else class="ui-icon" />{{ pendingText }}</span>
  </button>
</template>

<style scoped>
/* 两种文案共用一个网格单元，提交时不挤动相邻操作。 */
.task-button { display: inline-grid; }
.task-button > span {
  grid-area: 1 / 1;
  display: inline-flex;
  justify-content: center;
  align-items: center;
  gap: var(--space-2);
}
.task-button > span[aria-hidden="true"] { visibility: hidden; }
.task-button:disabled[aria-busy="false"] {
  opacity: 1;
  color: var(--color-muted);
  background: var(--color-subtle);
  border-color: var(--color-line);
}
.task-button[aria-busy="true"] { opacity: 1; cursor: progress; }
</style>
