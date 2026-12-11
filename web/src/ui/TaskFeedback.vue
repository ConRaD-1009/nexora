<script setup lang="ts">
/** 给异步操作提供独立播报区，区分一般进度与需要提醒的错误。 */

import UiIcon from './UiIcon.vue'
withDefaults(defineProps<{ tone?: 'info' | 'success' | 'error'; message: string }>(), { tone: 'info' })
</script>

<template>
  <div :role="tone === 'error' ? 'alert' : 'status'">
    <p v-if="message" class="task-feedback" :data-tone="tone">
      <UiIcon :name="tone === 'error' ? 'alert' : tone === 'success' ? 'check' : 'info'" />
      <span>{{ message }}</span>
    </p>
  </div>
</template>
