<script setup lang="ts">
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
