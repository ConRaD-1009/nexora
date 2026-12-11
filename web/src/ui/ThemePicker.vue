<script setup lang="ts">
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
