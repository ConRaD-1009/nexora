/** 维护当前浏览器的主题偏好，并同步系统配色和其他标签页的偏好变化。 */

import { readonly, ref } from 'vue'

const storageKey = 'nexora-theme'
export type ThemePreference = 'system' | 'light' | 'dark'
const system = window.matchMedia('(prefers-color-scheme: dark)')

function parse(value: string | null): ThemePreference {
  return value === 'light' || value === 'dark' ? value : 'system'
}

function stored(): ThemePreference {
  try { return parse(window.localStorage.getItem(storageKey)) }
  catch { return 'system' }
}

const preference = ref(stored())
export const themePreference = readonly(preference)

function applyTheme() {
  document.documentElement.dataset.theme = preference.value === 'system'
    ? (system.matches ? 'dark' : 'light') : preference.value
}

export function setTheme(value: string) {
  preference.value = parse(value)
  applyTheme()
  try { window.localStorage.setItem(storageKey, preference.value) }
  catch { /* 存储不可用时，主题仍在本页生效，直到重新加载。 */ }
}

applyTheme()
system.addEventListener('change', applyTheme)
window.addEventListener('storage', (event) => {
  if (event.key !== storageKey && event.key !== null) return
  preference.value = stored()
  applyTheme()
})
