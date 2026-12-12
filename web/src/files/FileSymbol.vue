<script setup lang="ts">
import { computed } from 'vue'
import UiIcon from '../ui/UiIcon.vue'

const props = defineProps<{ name: string; directory?: boolean }>()
const icon = computed(() => {
  if (props.directory) return 'folder'
  if (/\.(zip|7z|tar|gz|rar|xz)$/i.test(props.name)) return 'archive'
  if (/\.(png|jpg|jpeg|svg|webp|gif|avif)$/i.test(props.name)) return 'picture'
  return 'file'
})
</script>

<template>
  <span class="card-symbol file-symbol" :data-kind="icon" aria-hidden="true"><UiIcon :name="icon" /></span>
</template>

<style scoped>
.file-symbol[data-kind="folder"] { color: var(--color-warning); background: var(--color-warning-bg); }
.file-symbol[data-kind="file"] { color: var(--color-info); background: var(--color-info-bg); }
.file-symbol[data-kind="archive"] { color: var(--color-muted); background: var(--color-subtle); }
</style>
