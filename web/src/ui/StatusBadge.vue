<script setup lang="ts">
/** 统一状态标签的图标和语义色，配合调用方的文字说明状态。 */

import UiIcon from './UiIcon.vue'
withDefaults(defineProps<{ tone?: 'neutral' | 'success' | 'warning' | 'error' | 'info' }>(), { tone: 'neutral' })
</script>

<template>
  <span class="status-badge" :data-tone="tone">
    <UiIcon :name="tone === 'success' ? 'check' : tone === 'error' || tone === 'warning' ? 'alert' : 'info'" />
    <slot />
  </span>
</template>
