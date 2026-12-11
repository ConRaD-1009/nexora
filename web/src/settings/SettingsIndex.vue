<script setup lang="ts">
/** 以分组列表展示设置入口；调用方根据当前角色提供可见条目。 */

import PageHeader from '../ui/PageHeader.vue'
import UiIcon from '../ui/UiIcon.vue'

defineProps<{ readOnly?:boolean; descriptors: { title: string; entries: { key:string; label:string; detail:string }[] }[] }>()
defineEmits<{ navigate: [key:string] }>()
</script>

<template>
  <PageHeader title="设置" :description="readOnly ? '可查看应用设置，系统设置和修改操作仅对管理员开放。' : '管理 Nexora 系统选项和各应用的权限。'" />
  <div class="stack">
    <section v-for="group in descriptors" :key="group.title" class="panel settings-group">
      <h2>{{ group.title }}</h2>
      <ul class="settings-links">
        <li v-for="entry in group.entries" :key="entry.key">
          <button type="button" @click="$emit('navigate', entry.key)">
            <span><strong>{{ entry.label }}</strong><small>{{ entry.detail }}</small></span>
            <UiIcon name="arrow" />
          </button>
        </li>
      </ul>
    </section>
  </div>
</template>
