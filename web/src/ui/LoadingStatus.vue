<script setup lang="ts">
import UiSpinner from './UiSpinner.vue'
</script>

<template>
  <p role="status" class="loading-status"><UiSpinner /><slot /></p>
</template>

<style scoped>
.loading-status {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  min-height: var(--target);
  margin: 0;
  color: var(--color-muted);
}
.spinner { color: var(--color-primary); }
</style>
