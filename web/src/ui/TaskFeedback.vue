<script setup lang="ts">
/** 给异步操作提供独立播报区，区分一般进度与需要提醒的错误。 */

import UiIcon from './UiIcon.vue'
import UiSpinner from './UiSpinner.vue'
withDefaults(defineProps<{ tone?: 'info' | 'success' | 'error'; message: string; pending?: boolean }>(), { tone: 'info' })
</script>

<template>
  <div class="task-region" :role="tone === 'error' ? 'alert' : 'status'">
    <p v-if="message" class="task-feedback" :data-tone="tone">
      <UiSpinner v-if="pending" />
      <UiIcon v-else :name="tone === 'error' ? 'alert' : tone === 'success' ? 'check' : 'info'" />
      <span>{{ message }}</span>
    </p>
  </div>
</template>
