<script setup lang="ts">
/** 工具页在已获取的列表中查找，区分没有数据和没有匹配结果。 */
import { ref } from 'vue'
import DataList from './DataList.vue'
import UiIcon from './UiIcon.vue'

defineProps<{
  label: string; search: string; count: number; total: number; emptyText: string; kind: 'files' | 'apps'
}>()
const query = defineModel<string>({ required: true })
const input = ref<HTMLInputElement>()
function clear() {
  query.value = ''
  input.value?.focus()
}
</script>

<template>
  <section class="panel collection" :aria-label="label">
    <header class="collection-bar">
      <div class="collection-title">
        <slot name="title"><h2>{{ label }}</h2></slot>
        <span class="collection-count data-number" role="status">{{ query.trim() ? count + ' / ' : '' }}{{ total }} 项</span>
      </div>
      <div v-if="total || query || $slots.tools" class="collection-tools">
        <div v-if="total || query" class="collection-search">
          <UiIcon name="search" />
          <input ref="input" v-model="query" type="search" :aria-label="search" :placeholder="search" autocomplete="off" />
        </div>
        <slot name="tools" />
      </div>
    </header>
    <slot name="before" />
    <slot v-if="count" name="columns" />
    <DataList :label="label" :empty="!count" :empty-text="query.trim() ? '没有符合条件的结果。' : emptyText">
      <template #empty-icon>
        <UiIcon v-if="query.trim()" name="search" />
        <svg v-else class="collection-art" viewBox="0 0 112 76" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d="M6 63h100M14 28h6m-3-3v6m74-16h8m-4-4v8" stroke="var(--color-control)" />
          <g v-if="kind === 'files'">
            <path d="M24 58V23q0-4 4-4h19l6 7h29q4 0 4 4v28" fill="var(--color-selected)" />
            <g transform="rotate(8 60 32)">
              <rect x="42" y="10" width="36" height="42" rx="4" fill="var(--color-panel)" />
              <path d="M50 19h18m-18 7h12" stroke="var(--color-control)" />
            </g>
            <path d="M24 63l7-25q1-3 4-3h53q4 0 3 4l-6 21q-1 3-4 3z" fill="var(--color-selected)" />
            <path d="M56 55V43m-5 5 5-5 5 5" />
          </g>
          <g v-else>
            <rect x="26" y="13" width="54" height="50" rx="8" fill="var(--color-selected)" />
            <path d="M26 26h54M35 20h1m6 0h1M37 38h20m-20 9h12" />
            <path d="M76 30l16 6v10q0 12-16 20-16-8-16-20V36z" fill="var(--color-panel)" />
            <path d="m69 47 5 5 9-10" />
          </g>
        </svg>
      </template>
      <template #empty-action>
        <button v-if="query.trim()" type="button" class="plain" @click="clear">清除搜索</button>
        <slot v-else name="empty-action" />
      </template>
      <slot />
    </DataList>
    <slot v-if="count" name="footer" />
  </section>
</template>
