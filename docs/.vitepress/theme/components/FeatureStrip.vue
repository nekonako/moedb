<script setup lang="ts">
// Inline SVG line icons (24x24, stroke = currentColor -> brand gold).
const items = [
  {
    t: 'Keyboard-first TUI',
    d: 'Projects, connection manager, schema explorer, multi-tab SQL editor and results grid — all in one terminal window.',
    icon: '<rect x="2" y="5" width="20" height="14" rx="2"/><path d="M6 9h.01M10 9h.01M14 9h.01M18 9h.01"/><path d="M6 13h.01M10 13h.01M14 13h.01M18 13h.01"/><path d="M8 16.5h8"/>',
  },
  {
    t: 'One-shot mode',
    d: 'Pipe SQL in, get table / JSON / CSV / TSV on stdout and exit. Same safety rules, so it plugs into scripts and CI.',
    icon: '<path d="M13 2 3 14h9l-1 8 10-12h-9l1-8z"/>',
  },
  {
    t: 'Safety by default',
    d: 'Per-connection read-only / read-write / locked modes, fail-closed SQL classification and automatic write transactions.',
    icon: '<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/>',
  },
  {
    t: 'Five adapters',
    d: 'PostgreSQL, MySQL / MariaDB, SQLite, MongoDB in mongosh-style dialect, and Redis with console + key browser.',
    icon: '<ellipse cx="12" cy="5" rx="9" ry="3"/><path d="M3 5v14c0 1.7 4 3 9 3s9-1.3 9-3V5"/><path d="M3 12c0 1.7 4 3 9 3s9-1.3 9-3"/>',
  },
  {
    t: 'Edit results in place',
    d: 'Inline row editing in the results grid, with a preview of the exact generated SQL before anything runs.',
    icon: '<path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"/>',
  },
  {
    t: 'Terminal native',
    d: 'True-color theming, keybinding palette, saved queries, CSV / JSON export — at home in any terminal.',
    icon: '<path d="m4 17 6-6-6-6"/><path d="M12 19h8"/>',
  },
]
</script>

<template>
  <div class="fstrip">
    <div v-for="f in items" :key="f.t" class="fstrip-item">
      <svg
        class="fstrip-ic"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="1.75"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true"
        v-html="f.icon"
      />
      <p class="fstrip-body"><strong>{{ f.t }}</strong> — {{ f.d }}</p>
    </div>
  </div>
</template>

<style scoped>
.fstrip {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
  gap: 20px 36px;
  margin: 72px 0 32px;
  padding-top: 36px;
  border-top: 1px solid var(--vp-c-divider);
}
.fstrip-item {
  display: flex;
  gap: 12px;
  align-items: flex-start;
}
.fstrip-ic {
  width: 20px;
  height: 20px;
  flex-shrink: 0;
  margin-top: 3px;
  color: var(--vp-c-brand-1);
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
