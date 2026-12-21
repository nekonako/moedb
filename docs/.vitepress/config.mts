import { defineConfig } from 'vitepress'

// GitHub Pages project site: keep both in sync.
const BASE = '/moedb/'

export default defineConfig({
  lang: 'en-US',
  title: 'moedb',
  description: 'A terminal-based database client built in Rust',
  base: BASE,
  srcDir: 'src',
  lastUpdated: true,
  head: [
    ['link', { rel: 'icon', type: 'image/svg+xml', href: BASE + 'favicon.svg' }],
  ],
  themeConfig: {
    siteTitle: 'moedb',
    logo: '/favicon.svg',
    nav: [
      { text: 'User Guide', link: '/intro' },
      { text: 'Developer', link: '/dev/' },
    ],
    sidebar: [
      {
        text: 'User Guide',
        collapsed: false,
        items: [
          { text: 'Introduction', link: '/intro' },
          { text: 'Installation', link: '/installation' },
          { text: 'Usage', collapsed: false, items: [
            { text: 'One-Shot Mode', link: '/usage/one-shot' },
            { text: 'Keybindings', link: '/usage/keybindings' },
            { text: 'Database Safety Modes', link: '/usage/modes' },
            { text: 'Projects & Connections', link: '/usage/projects' },
            { text: 'Results & Row Editing', link: '/usage/results' },
            { text: 'Adapters', link: '/usage/adapters', items: [
              { text: 'PostgreSQL', link: '/usage/adapters/postgres' },
              { text: 'MySQL / MariaDB', link: '/usage/adapters/mysql' },
              { text: 'SQLite', link: '/usage/adapters/sqlite' },
              { text: 'MongoDB', link: '/usage/adapters/mongo' },
              { text: 'Redis', link: '/usage/adapters/redis' },
            ]},
          ]},
          { text: 'Configuration', link: '/configuration' },
        ],
      },
      {
        text: 'Developer Guide',
        collapsed: false,
        items: [
          { text: 'Overview', link: '/dev/' },
          { text: 'Architecture', link: '/dev/architecture' },
          { text: 'Project Map', link: '/generated/project_map' },
          { text: 'Contributing', link: '/dev/contributing' },
        ],
      },
    ],
    socialLinks: [{ icon: 'github', link: 'https://github.com/nekonako/moedb' }],
    search: { provider: 'local' },
    editLinks: true,
    editLinkText: 'Edit this page on GitHub',
    docsRepo: 'nekonako/moedb',
    docsBranch: 'main',
    docsDir: 'docs/src',
    outline: { level: [2, 3], label: 'On this page' },
    docFooter: { prev: 'Previous', next: 'Next' },
    footer: {
      message: 'MIT licensed',
      copyright: 'Copyright \u00a9 moedb contributors',
    },
  },
})
