<script setup lang="ts">
import { onBeforeUnmount, ref } from 'vue'

const CMD = 'curl -fsSL https://nekonako.github.io/moedb/install.sh | sh'
const copied = ref(false)
let timer: ReturnType<typeof setTimeout> | undefined

async function copy() {
  try {
    await navigator.clipboard.writeText(CMD)
  } catch {
    // fallback for non-secure contexts / old browsers
    const ta = document.createElement('textarea')
    ta.value = CMD
    ta.style.cssText = 'position:fixed;opacity:0'
    document.body.appendChild(ta)
    ta.select()
    document.execCommand('copy')
    ta.remove()
  }
  copied.value = true
  clearTimeout(timer)
  timer = setTimeout(() => (copied.value = false), 2400)
}

onBeforeUnmount(() => clearTimeout(timer))
</script>

<template>
  <div class="install">
    <code class="install-cmd">
      <span class="install-dollar" aria-hidden="true">$</span>
      <span class="install-text">curl -fsSL https://nekonako.github.io/moedb/install.sh | sh</span>
    </code>
    <button class="install-copy" type="button" @click="copy">
      <span v-if="!copied">copy</span>
      <span v-else class="install-done">✓ copied</span>
    </button>
  </div>
</template>

<style scoped>
.install {
  display: flex;
  align-items: stretch;
  justify-content: center;
  gap: 10px;
  flex-wrap: wrap;
  margin: 4px auto 0;
}
.install-cmd {
  display: inline-flex;
  align-items: center;
  gap: 10px;
  padding: 9px 16px;
  border: 1px solid #343336;
  border-radius: 9px;
  background: #1b1b1c;
  font-family: var(--vp-font-family-mono);
  font-size: 13.5px;
  color: #d0c3b7;
  white-space: nowrap;
  max-width: 100%;
  overflow-x: auto;
}
.install-dollar {
  color: #c5a477;
  font-weight: 600;
}
.install-copy {
  padding: 9px 14px;
  border: 1px solid rgb(197 164 119 / 45%);
  border-radius: 9px;
  background: transparent;
  color: #c5a477;
  font: 600 13px/1 var(--vp-font-family-mono);
  cursor: pointer;
  transition: border-color 0.15s, background 0.15s;
}
.install-copy:hover {
  border-color: #c5a477;
  background: rgb(197 164 119 / 10%);
}
.install-done {
  color: #929b7c;
}
@media (max-width: 520px) {
  .install-cmd {
    white-space: normal;
  }
}
</style>
