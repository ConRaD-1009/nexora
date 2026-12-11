<script setup lang="ts">
/** 统一桌面侧栏、移动端导航抽屉和独立页面的外框。 */

import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import logo from '../assets/brand/nexora-mark.svg'
import NavigationList, { type NavGroup } from './NavigationList.vue'
import UiIcon from './UiIcon.vue'
import ThemePicker from './ThemePicker.vue'
import { setDialogScrollLock } from './dialogScroll'

defineProps<{
  authenticated: boolean; groups: NavGroup[]; current: string; title: string;
  section?: string; user?: string; role?: string; version?: string; busy?: boolean;
}>()
const emit = defineEmits<{ navigate: [key: string]; logout: [] }>()
const drawer = ref<HTMLDialogElement>()
const drawerOpen = ref(false)
const closeButton = ref<HTMLButtonElement>()
const menuButton = ref<HTMLButtonElement>()
const main = ref<HTMLElement>()
let viewport: MediaQueryList | undefined

function showDrawer() {
  if (!drawer.value || drawer.value.open) return
  drawer.value.showModal()
  setDialogScrollLock(drawer.value, true)
  drawerOpen.value = true
  closeButton.value?.focus()
}

function closeDrawer(restore = true) {
  if (!drawer.value?.open) return
  drawer.value.close()
  setDialogScrollLock(drawer.value, false)
  drawerOpen.value = false
  if (restore) menuButton.value?.focus()
}

function navigate(key: string) {
  closeDrawer(false)
  emit('navigate', key)
}

function adapt(event: MediaQueryListEvent) {
  if (event.matches && drawerOpen.value) {
    closeDrawer(false)
    main.value?.querySelector<HTMLElement>('[data-page-title]')?.focus()
  }
}

onMounted(() => {
  viewport = window.matchMedia('(min-width: 801px)')
  viewport.addEventListener('change', adapt)
})
watch(drawer, (next, previous) => {
  if (!next && previous) {
    setDialogScrollLock(previous, false)
    drawerOpen.value = false
  }
})
onBeforeUnmount(() => {
  viewport?.removeEventListener('change', adapt)
  if (drawer.value) setDialogScrollLock(drawer.value, false)
})
</script>

<template>
  <a class="skip-link" href="#main-content">跳到主要内容</a>
  <div v-if="authenticated" class="app-shell">
    <aside class="desktop-sidebar">
      <div class="shell-brand"><img :src="logo" alt="" /><div><strong>Nexora</strong><small>自托管工作台</small></div></div>
      <nav aria-label="主导航"><NavigationList :groups="groups" :current="current" :busy="busy" @navigate="navigate" /></nav>
      <div v-if="version" class="sidebar-footer"><span class="data-number">Nexora {{ version }}</span></div>
    </aside>
    <div class="shell-body">
      <header class="topbar">
        <button ref="menuButton" type="button" class="icon-button mobile-menu" aria-label="打开导航菜单"
          aria-controls="nexora-navigation" :aria-expanded="drawerOpen" @click="showDrawer"><UiIcon name="menu" /></button>
        <div class="topbar-path">
          <template v-if="section"><span class="path-parent">{{ section }}</span><UiIcon name="chevron" /></template>
          <span>{{ title }}</span>
        </div>
        <div class="topbar-account">
          <ThemePicker />
          <button type="button" class="account-button" :disabled="busy" aria-label="打开个人账户" @click="navigate('account')">
            <span class="account-symbol"><UiIcon name="user" /></span>
            <span class="account-name"><strong :title="user">{{ user }}</strong><small>{{ role }}</small></span>
          </button>
          <button type="button" class="icon-button desktop-logout" :disabled="busy" aria-label="退出登录" title="退出登录" @click="emit('logout')"><UiIcon name="logout" /></button>
        </div>
      </header>
      <main id="main-content" ref="main" class="main-content" tabindex="-1"><slot /></main>
    </div>
    <dialog id="nexora-navigation" ref="drawer" class="nav-drawer overlay" aria-label="主导航菜单"
      @cancel.prevent="closeDrawer()" @click.self="closeDrawer()">
      <div class="drawer-inner">
        <div class="drawer-heading">
          <div class="shell-brand"><img :src="logo" alt="" /><div><strong>Nexora</strong><small>自托管工作台</small></div></div>
          <button ref="closeButton" type="button" class="icon-button" aria-label="关闭导航菜单" @click="closeDrawer()"><UiIcon name="close" /></button>
        </div>
        <nav aria-label="主导航"><NavigationList :groups="groups" :current="current" :busy="busy" @navigate="navigate" /></nav>
        <div class="drawer-footer">
          <button type="button" :disabled="busy" @click="closeDrawer(); emit('logout')"><UiIcon name="logout" />退出登录</button>
          <small v-if="version" class="data-number">Nexora {{ version }}</small>
        </div>
      </div>
    </dialog>
  </div>
  <div v-else class="single-shell">
    <header class="single-header">
      <div class="shell-brand"><img :src="logo" alt="" /><div><strong>Nexora</strong><small>自托管工作台</small></div></div>
      <ThemePicker />
    </header>
    <main id="main-content" class="single-main" tabindex="-1"><slot /></main>
  </div>
</template>
