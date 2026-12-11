<script setup lang="ts">
defineProps<{ label: string; empty?: boolean; emptyText?: string }>()
</script>

<template>
  <div v-if="empty" class="empty-state">
    <p>{{ emptyText ?? '还没有记录。' }}</p>
    <slot name="empty-action" />
  </div>
  <ul v-else class="rows data-list" :aria-label="label"><slot /></ul>
</template>
