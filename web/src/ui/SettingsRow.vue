<script setup lang="ts">
import { computed, useId } from 'vue'
import FieldHelp from './FieldHelp.vue'

const props = defineProps<{ label: string; help?: string; hint?: string; error?: string }>()
const id = useId()
const hintId = id + '-hint'
const errorId = id + '-error'
const describedBy = computed(() => [props.hint && hintId, props.error && errorId].filter(Boolean).join(' ') || undefined)
</script>

<template>
  <div class="settings-row">
    <div class="settings-label">
      <label :for="id">{{ label }}</label>
      <FieldHelp v-if="help" :label="'了解' + label" :text="help" />
    </div>
    <div class="settings-control">
      <slot :id="id" :describedBy="describedBy" :invalid="Boolean(error)" />
      <p v-if="hint" :id="hintId" class="field-hint">{{ hint }}</p>
      <p v-if="error" :id="errorId" class="field-error">{{ error }}</p>
    </div>
  </div>
</template>
