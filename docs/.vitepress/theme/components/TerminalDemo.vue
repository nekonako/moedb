<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref } from 'vue'

interface Line {
  text: string
  cls?: string
  pre?: string
}

type Step =
  | { kind: 'type'; text: string; cls?: string; pre?: string; speed?: number; pause?: number }
  | { kind: 'line'; text: string; cls?: string; pre?: string; delay?: number }
  | { kind: 'blank' }
  | { kind: 'pause'; ms: number }
  | { kind: 'clear' }

// ---- box-drawing helpers (fixed width so frames align in monospace) ----
const W = 38
const inner = W - 2
const lid = (t?: string) =>
  t ? '╭─ ' + t + ' ' + '─'.repeat(inner - 3 - t.length) + '╮' : '╭' + '─'.repeat(inner) + '╮'
const bar = (s: string) => '│' + (' ' + s).padEnd(inner) + '│'
const bot = () => '╰' + '─'.repeat(inner) + '╯'
const sqlLine = (s: string) => '│' + (' ' + s).padEnd(inner) + '│'

const projectsBox = [lid('projects · shop'), bar('▸ shop-demo'), bar('  sandbox'), bot()]

const conns: Array<[string, string, string]> = [
  ['▸ postgres', 'localhost:5432', 'RW'],
  ['  sqlite', './shop.db', 'RO'],
  ['  redis', 'localhost:6379', 'RW'],
]
const connsBox = [
  lid('connections · shop-demo'),
  ...conns.map(([e, h, m]) => '│' + (' ' + e.padEnd(10) + h.padEnd(16) + m).padEnd(inner) + '│'),
  bot(),
]

const gridBox = [
  '┌────┬─────────┬──────────────────────┐',
  '│ id │ name    │ email                │',
  '├────┼─────────┼──────────────────────┤',
  '│  1 │ Alice   │ alice@example.com    │',
  '│  2 │ Bob     │ bob@example.com      │',
  '│  3 │ Carol   │ carol@example.com    │',
  '└────┴─────────┴──────────────────────┘',
]

const SQL = [sqlLine('SELECT id, name, email'), sqlLine('FROM customers'), sqlLine('LIMIT 3;')].join(
  '\n'
)

const SCRIPT: Step[] = [
  { kind: 'type', text: 'moedb', speed: 70, pause: 450 },
  { kind: 'line', text: '  moedb v0.1.0 · workspace ready', cls: 'dim', delay: 420 },
  { kind: 'blank' },
  ...projectsBox.map((text) => ({ kind: 'line', text, cls: 'box' }) as Step),
  { kind: 'pause', ms: 1400 },
  { kind: 'clear' },
  ...connsBox.map((text) => ({ kind: 'line', text, cls: 'box' }) as Step),
  { kind: 'pause', ms: 1600 },
  { kind: 'clear' },
  { kind: 'line', text: lid('editor · postgres'), cls: 'box' },
  { kind: 'type', text: SQL, speed: 18, pause: 800 },
  { kind: 'line', text: bot(), cls: 'box' },
  { kind: 'pause', ms: 1000 },
  { kind: 'clear' },
  ...gridBox.map((text) => ({ kind: 'line', text, cls: 'tbl', delay: 70 }) as Step),
  { kind: 'line', text: '  3 rows · 12 ms · mode: rw', cls: 'ok', delay: 350 },
  { kind: 'pause', ms: 1700 },
  { kind: 'clear' },
  {
    kind: 'type',
    pre: '$ ',
    text: 'moedb shop/postgres -c "SELECT count(*) AS orders FROM orders" --json',
    speed: 14,
    pause: 500,
  },
  { kind: 'line', text: '[{"orders": 42}]', cls: 'ok', delay: 450 },
  { kind: 'line', text: '  data on stdout · notices on stderr · exit 0', cls: 'dim', delay: 350 },
  { kind: 'pause', ms: 5200 },
]

// ---- playback engine ----
const screen = ref<HTMLElement>()
const lines = ref<Line[]>([{ text: '  moedb v0.1.0 · terminal database workspace', cls: 'dim' }])
const typing = ref('')
const typingPre = ref('')
let alive = true

const wait = (ms: number) => new Promise<void>((r) => setTimeout(r, ms))

function scroll() {
  nextTick(() => {
    const el = screen.value
    if (el) {
      el.scrollTop = el.scrollHeight
      el.scrollLeft = el.scrollWidth
    }
  })
}

async function step(s: Step) {
  switch (s.kind) {
    case 'clear':
      lines.value = []
      typing.value = ''
      typingPre.value = ''
      break
    case 'pause':
      await wait(s.ms)
      break
    case 'blank':
      lines.value.push({ text: '' })
      scroll()
      await wait(140)
      break
    case 'line':
      lines.value.push({ text: s.text, cls: s.cls, pre: s.pre })
      scroll()
      await wait(s.delay ?? 110)
      break
    case 'type': {
      typingPre.value = s.pre ?? ''
      const speed = s.speed ?? 24
      for (let i = 1; i <= s.text.length; i++) {
        if (!alive) return
        typing.value = s.text.slice(0, i)
        scroll()
        await wait(s.text[i - 1] === '\n' ? speed * 6 : speed)
      }
      await wait(s.pause ?? 300)
      lines.value.push({ text: s.text, cls: s.cls, pre: s.pre })
      typing.value = ''
      typingPre.value = ''
      scroll()
      break
    }
  }
}

async function run() {
  while (alive) {
    for (const s of SCRIPT) {
      if (!alive) return
      await step(s)
    }
  }
}

// reduced motion / no-JS fallback: full transcript, no playback
function renderStatic() {
  const out: Line[] = []
  for (const s of SCRIPT) {
    if (s.kind === 'line' || s.kind === 'type') out.push({ text: s.text, cls: s.cls, pre: s.pre })
    else if (s.kind === 'blank') out.push({ text: '' })
    else if (s.kind === 'clear') out.push({ text: '' })
  }
  lines.value = out
  scroll()
}

onMounted(() => {
  if (window.matchMedia?.('(prefers-reduced-motion: reduce)').matches) {
    renderStatic()
    return
  }
  run()
})

onBeforeUnmount(() => {
  alive = false
})
</script>

<template>
  <div class="term-wrap">
    <div
      class="term"
      role="img"
      aria-label="Animated demo of moedb: launching the TUI, browsing projects and connections with safety modes, writing a SQL query in the editor, seeing the results grid, then running a one-shot query that prints JSON."
    >
      <div class="term-bar">
        <span class="term-dot" style="background: #b88991"></span>
        <span class="term-dot" style="background: #d19a80"></span>
        <span class="term-dot" style="background: #929b7c"></span>
        <span class="term-title">moedb — zsh</span>
      </div>
      <div ref="screen" class="term-screen">
        <div v-for="(l, i) in lines" :key="i" class="term-line" :class="l.cls">
          <span v-if="l.pre" class="term-pre">{{ l.pre }}</span
          >{{ l.text }}
        </div>
        <div class="term-line">
          <span class="term-pre">{{ typingPre || '$' }}</span
          >{{ typing }}<span class="term-cursor">▊</span>
        </div>
      </div>
    </div>
    <p class="term-cap">
      projects · connections with safety modes · SQL editor · results grid · one-shot mode — all in
      one binary.
    </p>
  </div>
</template>

<style scoped>
.term-wrap {
  max-width: 680px;
  margin: 28px auto 0;
}
.term {
  border: 1px solid #343336;
  border-radius: 12px;
  background: #1b1b1c;
  box-shadow: 0 18px 50px -18px rgb(0 0 0 / 55%);
  overflow: hidden;
}
.term-bar {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 10px 14px;
  background: #252527;
  border-bottom: 1px solid #343336;
}
.term-dot {
  width: 11px;
  height: 11px;
  border-radius: 50%;
  opacity: 0.9;
}
.term-title {
  margin-left: 8px;
  font: 12px/1 var(--vp-font-family-mono);
  color: #776b65;
  letter-spacing: 0.4px;
}
.term-screen {
  height: 300px;
  padding: 16px 18px;
  overflow: auto;
  font: 13.5px/1.55 var(--vp-font-family-mono);
  color: #d0c3b7;
  white-space: pre;
  scrollbar-width: thin;
  scrollbar-color: #343336 transparent;
}
.term-line {
  min-height: 1.55em;
  animation: line-in 0.18s ease-out;
}
.term-pre {
  color: #c5a477;
}
.term-line.dim {
  color: #776b65;
}
.term-line.box {
  color: #8995a5;
}
.term-line.tbl {
  color: #ddcdb9;
}
.term-line.ok {
  color: #929b7c;
}
.term-cursor {
  color: #c5a477;
  animation: term-blink 1.06s steps(1) infinite;
}
@keyframes term-blink {
  50% {
    opacity: 0;
  }
}
@keyframes line-in {
  from {
    opacity: 0;
    transform: translateY(2px);
  }
}
.term-cap {
  margin: 14px 0 0;
  text-align: center;
  font-size: 13px;
  color: var(--vp-c-text-3);
}
@media (max-width: 640px) {
  .term-screen {
    height: 260px;
    padding: 12px;
    font-size: 12px;
  }
}
@media (prefers-reduced-motion: reduce) {
  .term-line,
  .term-cursor {
    animation: none;
  }
}
</style>
