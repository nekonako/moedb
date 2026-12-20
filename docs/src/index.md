---
layout: home

hero:
  name: dbx
  text: Your terminal database workspace
  tagline: Connection manager, schema explorer, SQL editor and results grid — one Rust binary, five adapters, zero GUI.
  image:
    src: /logo.svg
    alt: dbx
  actions:
    - theme: brand
      text: Get Started
      link: /intro
    - theme: alt
      text: View on GitHub
      link: https://github.com/nekonako/dbx

features:
  - icon: ⌨️
    title: Keyboard-first TUI
    details: Projects, connection manager, schema explorer, multi-tab SQL editor and a results grid — mouse and keyboard driven, in one terminal window.
  - icon: ⚡
    title: One-shot mode
    details: Pipe SQL in, get table / JSON / CSV / TSV on stdout and exit. Same safety rules as the TUI, so it plugs straight into scripts and CI.
  - icon: 🛡️
    title: Safety by default
    details: Per-connection read-only / read-write / locked modes, fail-closed SQL classification, server-side guards and write transactions wrapped automatically.
  - icon: 🗄️
    title: Five adapters
    details: PostgreSQL, MySQL / MariaDB, SQLite, MongoDB in mongosh-style dialect, and Redis with console + key browser.
  - icon: ✏️
    title: Edit results in place
    details: Inline row editing in the results grid, with a preview of the exact generated SQL before anything runs.
  - icon: 🎨
    title: Terminal native
    details: True-color theming, keybinding palette, saved queries, CSV / JSON export — it feels at home in any terminal.
---
