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
  catch { /* The choice still applies until this page is reloaded. */ }
}

applyTheme()
system.addEventListener('change', applyTheme)
window.addEventListener('storage', (event) => {
  if (event.key !== storageKey && event.key !== null) return
  preference.value = stored()
  applyTheme()
})
