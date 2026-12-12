<script setup lang="ts">
/** 由 SettingsRow 提供固定名称，原生复选框负责焦点、空格键和表单状态。 */
import UiIcon from './UiIcon.vue'

defineOptions({ inheritAttrs: false })
withDefaults(defineProps<{ onText?: string; offText?: string }>(), { onText: '开启', offText: '关闭' })
const checked = defineModel<boolean>({ required: true })

function toggle(event: KeyboardEvent) {
  if (!event.repeat && event.currentTarget instanceof HTMLInputElement) event.currentTarget.click()
}
</script>

<template>
  <span class="setting-switch">
    <input v-model="checked" v-bind="$attrs" type="checkbox" role="switch" @keydown.enter.prevent="toggle" />
    <span class="switch-track" aria-hidden="true">
      <UiIcon class="switch-check" name="check" />
      <span class="switch-thumb" />
    </span>
    <span class="switch-state" aria-hidden="true">
      <span :class="{ visible: checked }">{{ onText }}</span>
      <span :class="{ visible: !checked }">{{ offText }}</span>
    </span>
  </span>
</template>

<style scoped>
.setting-switch {
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: var(--space-3);
  min-height: var(--target);
  max-width: 100%;
  vertical-align: middle;
  font-weight: 650;
}
input {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  margin: 0;
  opacity: 0;
  cursor: pointer;
  -webkit-tap-highlight-color: transparent;
}
.switch-track {
  --travel: 24px;
  position: relative;
  pointer-events: none;
  flex: none;
  width: 72px;
  height: 32px;
  padding: 3px;
  border-radius: 16px;
  background: var(--color-switch-off);
  transition: background-color var(--motion-switch) var(--motion-enter);
}
.switch-thumb {
  display: block;
  width: calc(100% - var(--travel));
  height: 100%;
  border-radius: inherit;
  background: var(--color-switch-thumb);
  translate: 0;
  transition: translate var(--motion-switch) cubic-bezier(.36, .08, .32, 1),
    scale var(--motion-feedback) var(--motion-enter);
}
.switch-check {
  position: absolute;
  inset: 7px auto auto 6px;
  width: 18px;
  height: 18px;
  color: var(--color-switch-thumb);
  opacity: 0;
  transition: opacity var(--motion-feedback) var(--motion-enter);
}
.switch-state {
  display: grid;
  color: var(--color-muted);
  pointer-events: none;
  transition: color var(--motion-feedback) var(--motion-enter);
}
.switch-state > span { grid-area: 1 / 1; visibility: hidden; }
.switch-state .visible { visibility: visible; }
input:checked + .switch-track { background: var(--color-switch-on); }
input:checked + .switch-track .switch-thumb { translate: var(--travel); }
input:checked + .switch-track .switch-check { opacity: 1; }
input:checked ~ .switch-state { color: var(--color-primary); }
input:focus-visible + .switch-track { outline: 3px solid var(--color-focus); outline-offset: 3px; }
input:disabled { cursor: not-allowed; }
input:disabled + .switch-track { opacity: .55; }
input:disabled ~ .switch-state { color: var(--color-muted); }
@media (prefers-reduced-motion: no-preference) {
  input:active:enabled + .switch-track .switch-thumb { scale: 1.09 .96; }
}
@media (hover: hover) {
  input:hover:enabled + .switch-track { background: color-mix(in srgb, var(--color-switch-off) 88%, var(--color-text)); }
  input:hover:enabled:checked + .switch-track { background: color-mix(in srgb, var(--color-switch-on) 88%, var(--color-text)); }
}
@media (forced-colors: active) {
  input { opacity: 1; width: 24px; }
  .switch-track { visibility: hidden; width: 24px; }
}
</style>
