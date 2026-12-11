<script setup lang="ts">
/** 用同一分组数据渲染桌面和窄屏导航，标记当前入口并发出导航事件。 */

import UiIcon from './UiIcon.vue'

export interface NavItem { key: string; label: string; icon?: string }
export interface NavGroup { key: string; label?: string; icon?: string; items: NavItem[] }

defineProps<{ groups: NavGroup[]; current: string; busy?: boolean }>()
const emit = defineEmits<{ navigate: [key: string] }>()
</script>

<template>
  <div class="nav-groups">
    <div v-for="group in groups" :key="group.key" class="nav-group">
      <div v-if="group.label" class="nav-group-label"><UiIcon v-if="group.icon" :name="group.icon" />{{ group.label }}</div>
      <button v-for="item in group.items" :key="item.key" type="button" class="nav-item"
        :class="{ 'nav-child': group.label }" :aria-current="current === item.key ? 'page' : undefined"
        :disabled="busy" @click="emit('navigate', item.key)">
        <UiIcon v-if="item.icon" :name="item.icon" />
        <span>{{ item.label }}</span>
      </button>
    </div>
  </div>
</template>
