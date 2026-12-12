<script setup lang="ts">
/** 为每个页面提供可聚焦的主标题、简要说明和可选的主要操作。 */

import UiSpinner from './UiSpinner.vue'

defineProps<{ title: string; description?: string; pending?: boolean }>()
</script>

<template>
  <header class="page-header" :aria-busy="pending || undefined">
    <div>
      <h1 data-page-title tabindex="-1">{{ title }}<UiSpinner v-if="pending" /></h1>
      <p v-if="description" class="muted">{{ description }}</p>
    </div>
    <div v-if="$slots.action" class="page-header-action"><slot name="action" /></div>
  </header>
</template>
