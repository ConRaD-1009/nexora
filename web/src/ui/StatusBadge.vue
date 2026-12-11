<script setup lang="ts">
import UiIcon from './UiIcon.vue'
withDefaults(defineProps<{ tone?: 'neutral' | 'success' | 'warning' | 'error' | 'info' }>(), { tone: 'neutral' })
</script>

<template>
  <span class="status-badge" :data-tone="tone">
    <UiIcon :name="tone === 'success' ? 'check' : tone === 'error' || tone === 'warning' ? 'alert' : 'info'" />
    <slot />
  </span>
</template>
