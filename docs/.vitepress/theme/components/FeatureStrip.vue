<script setup lang="ts">
const items = [
  {
    i: '⌨️',
    t: 'Keyboard-first TUI',
    d: 'Projects, connection manager, schema explorer, multi-tab SQL editor and results grid — all in one terminal window.',
  },
  {
    i: '⚡',
    t: 'One-shot mode',
    d: 'Pipe SQL in, get table / JSON / CSV / TSV on stdout and exit. Same safety rules, so it plugs into scripts and CI.',
  },
  {
    i: '🛡️',
    t: 'Safety by default',
    d: 'Per-connection read-only / read-write / locked modes, fail-closed SQL classification and automatic write transactions.',
  },
  {
    i: '🗄️',
    t: 'Five adapters',
    d: 'PostgreSQL, MySQL / MariaDB, SQLite, MongoDB in mongosh-style dialect, and Redis with console + key browser.',
  },
  {
    i: '✏️',
    t: 'Edit results in place',
    d: 'Inline row editing in the results grid, with a preview of the exact generated SQL before anything runs.',
  },
  {
    i: '🎨',
    t: 'Terminal native',
    d: 'True-color theming, keybinding palette, saved queries, CSV / JSON export — at home in any terminal.',
  },
]
</script>

<template>
  <div class="fstrip">
    <div v-for="f in items" :key="f.t" class="fstrip-item">
      <span class="fstrip-ic" aria-hidden="true">{{ f.i }}</span>
      <p class="fstrip-body"><strong>{{ f.t }}</strong> — {{ f.d }}</p>
    </div>
  </div>
</template>

<style scoped>
.fstrip {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
  gap: 20px 36px;
  margin: 8px 0 32px;
}
.fstrip-item {
  display: flex;
  gap: 12px;
  align-items: flex-start;
}
.fstrip-ic {
  font-size: 20px;
  line-height: 1.5;
}
.fstrip-body {
  margin: 0;
  font-size: 14.5px;
  line-height: 1.65;
  color: var(--vp-c-text-2);
}
.fstrip-body strong {
  color: var(--vp-c-text-1);
  font-weight: 600;
}
</style>
