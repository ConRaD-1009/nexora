<script setup lang="ts">
/** 在带可访问名称的内容列表与空状态之间切换，条目及后续动作由调用方提供。 */

defineProps<{ label: string; empty?: boolean; emptyText?: string }>()
</script>

<template>
  <div v-if="empty" class="empty-state">
    <slot name="empty-icon" />
    <p>{{ emptyText ?? '还没有记录。' }}</p>
    <slot name="empty-action" />
  </div>
  <ul v-else class="rows data-list" :aria-label="label"><slot /></ul>
</template>
