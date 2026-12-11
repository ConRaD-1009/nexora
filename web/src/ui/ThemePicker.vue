<script setup lang="ts">
/** 显示浅色、深色和跟随系统三个主题选项，偏好由主题模块管理。 */

import { setTheme, themePreference } from '../theme'
import UiIcon from './UiIcon.vue'
</script>

<template>
  <div class="theme-picker">
    <UiIcon :name="themePreference === 'system' ? 'display' : themePreference === 'dark' ? 'moon' : 'sun'" />
    <select aria-label="外观主题" :value="themePreference"
      @change="setTheme(($event.target as HTMLSelectElement).value)">
      <option value="system">跟随系统</option>
      <option value="light">浅色</option>
      <option value="dark">深色</option>
    </select>
  </div>
</template>
