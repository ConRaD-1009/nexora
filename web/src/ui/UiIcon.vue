<script setup lang="ts">
/** 集中维护共享 SVG 图标路径。图标作为装饰，控件名称由调用方提供。 */

defineProps<{ name: string }>()
const paths: Record<string, string> = {
  home: 'M3 10.5 12 3l9 7.5V21h-6v-6H9v6H3z',
  folder: 'M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z',
  settings: 'M4 7h16M4 12h16M4 17h16M8 5v4m8 1v4m-6 1v4',
  sun: 'M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.4 1.4m11.2 11.2L19 19M5 19l1.4-1.4M17.6 6.4 19 5m-3 7a4 4 0 1 1-8 0 4 4 0 0 1 8 0z',
  moon: 'M20.5 15.3A9 9 0 0 1 8.7 3.5 9 9 0 1 0 20.5 15.3z',
  display: 'M4 5h16a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1zm8 12v4m-4 0h8',
  user: 'M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2m12-14a4 4 0 1 1-8 0 4 4 0 0 1 8 0z',
  logs: 'M5 4h14v16H5zM9 8h6m-6 4h6m-6 4h4',
  refresh: 'M20 7v5h-5m-11 5v-5h5m10.5-.5A7.5 7.5 0 0 0 6 7m-1.5 5.5A7.5 7.5 0 0 0 18 17',
  file: 'M6 3h8l4 4v14H6zM14 3v5h4M9 13h6m-6 4h6',
  folderPlus: 'M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM9 13h6m-3-3v6',
  archive: 'M3 4h18v5H3zM5 9v11h14V9m-9 4h4',
  picture: 'M3 4h18v16H3zM3 17l5-5 4 4 5-6 4 5M8 8h.1',
  storage: 'M3 13h18l-3-9H6zM3 13v7h18v-7M7 16.5h.1m3 0h.1',
  download: 'M12 3v12m-5-5 5 5 5-5M4 15v5h16v-5',
  search: 'M17 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0zm-2 5 6 6',
  lock: 'M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0v3m-4 5v2',
  plus: 'M5 12h14m-7-7v14',
  apps: 'M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z',
  shield: 'M12 3 4 6v5c0 5 3.5 8 8 10 4.5-2 8-5 8-10V6zM8.5 11.8l2.4 2.4 4.8-5',
  key: 'M14 14a6 6 0 1 0-4-4l-7 7v4h4v-3h3v-2zM16 8h.1',
  copy: 'M9 9h11v12H9zM5 16H4V3h11v2',
  link: 'M10 13a4 4 0 0 0 6 0l4-4a4 4 0 1 0-6-6l-2 2M14 11a4 4 0 0 0-6 0l-4 4a4 4 0 1 0 6 6l2-2',
  back: 'M20 12H5m6-6-6 6 6 6',
  more: 'M5 11.25a.75.75 0 1 0 0 1.5.75.75 0 1 0 0-1.5m7 0a.75.75 0 1 0 0 1.5.75.75 0 1 0 0-1.5m7 0a.75.75 0 1 0 0 1.5.75.75 0 1 0 0-1.5',
  bell: 'M5 10a7 7 0 0 1 14 0v4l2 3H3l2-3zM10 20q2 3 4 0',
  upload: 'M12 15V4m-5 5 5-5 5 5M4 15v5h16v-5',
  down: 'm6 9 6 6 6-6',
  menu: 'M4 6h16M4 12h16M4 18h16',
  close: 'm6 6 12 12M18 6 6 18',
  arrow: 'M4 12h15m-6-6 6 6-6 6',
  chevron: 'm9 6 6 6-6 6',
  pulse: 'M3 12h4l3-7 4 14 3-7h4',
  check: 'm5 12 4 4L19 6',
  info: 'M12 11v5m0-8h.01M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0z',
  question: 'M9.1 9a3 3 0 0 1 5.8 1c0 1.5-1.7 2.1-2.5 3.2M12 17h.01M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0z',
  alert: 'M12 8v5m0 3h.01M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0z',
  logout: 'M10 5H5v14h5m4-10 3 3-3 3m-5-3h11',
}
</script>

<template>
  <svg class="ui-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor"
    stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path :d="paths[name] ?? paths.info" />
  </svg>
</template>
