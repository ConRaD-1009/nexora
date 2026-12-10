<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'

const status = ref<'loading' | 'ok' | 'unavailable' | 'error'>('loading')
const version = ref('—')
const statusLabel = computed(() => ({
  loading: '检查中',
  ok: '运行正常',
  unavailable: '服务暂不可用',
  error: '无法获取状态',
})[status.value])

async function refresh() {
  status.value = 'loading'
  try {
    const response = await fetch('/api/health', { cache: 'no-store' })
    const health = await response.json()
    if (typeof health.version !== 'string' ||
        !((response.ok && health.status === 'ok') ||
          (response.status === 503 && health.status === 'unavailable'))) {
      throw new Error('Unexpected health response')
    }
    version.value = health.version
    status.value = health.status
  } catch {
    version.value = '—'
    status.value = 'error'
  }
}

onMounted(refresh)
</script>

<template>
  <header class="header">
    <div class="header-inner">
      <a class="brand" href="/">Nexora</a>
      <nav aria-label="主导航">
        <a href="/" aria-current="page">工作台</a>
      </nav>
    </div>
  </header>
  <main>
    <h1>工作台</h1>
    <section class="panel" aria-labelledby="service-heading">
      <div class="panel-heading">
        <h2 id="service-heading">服务状态</h2>
        <button type="button" :disabled="status === 'loading'" @click="refresh">
          刷新状态
        </button>
      </div>
      <dl aria-live="polite" :aria-busy="status === 'loading'">
        <div>
          <dt>运行状态</dt>
          <dd class="status" :class="status">{{ statusLabel }}</dd>
        </div>
        <div>
          <dt>服务版本</dt>
          <dd>{{ version }}</dd>
        </div>
      </dl>
    </section>
  </main>
</template>
