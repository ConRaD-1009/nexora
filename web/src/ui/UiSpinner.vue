<template>
  <svg class="ui-icon spinner" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" aria-hidden="true">
    <circle cx="12" cy="12" r="9" opacity=".18" />
    <circle class="arc" cx="12" cy="12" r="9" pathLength="100" stroke-linecap="round" stroke-dasharray="32 68" />
  </svg>
</template>

<style scoped>
.spinner { vertical-align: middle; }
@media (prefers-reduced-motion: no-preference) {
  /* 略过瞬时请求，短弧先伸展再收拢。静态模式保留圆弧和调用方的进度文字。 */
  .spinner {
    animation: reveal var(--motion-feedback) var(--motion-enter) var(--motion-feedback) backwards,
      spin 1s linear infinite;
  }
  .arc { animation: sweep 1.6s ease-in-out infinite; }
  @keyframes reveal { from { opacity: 0; } }
  @keyframes spin { to { transform: rotate(1turn); } }
  @keyframes sweep {
    0% { stroke-dasharray: 20 80; stroke-dashoffset: 0; }
    50% { stroke-dasharray: 70 30; stroke-dashoffset: -15; }
    100% { stroke-dasharray: 20 80; stroke-dashoffset: -100; }
  }
}
</style>
