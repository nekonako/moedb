## Dear Clankers or whatever you are, read this first.

This repository keeps ALL agent knowledge in `.clanker/` (gitignored).

1. **Read `.clanker/agents.md` first.** It holds the project conventions
   (stack, architecture, keybindings, engineering rules) plus the previous
   agent's session notes. Keep both parts updated as you work.
2. **If `.clanker/` doesn't exist yet** (fresh clone): run `mkdir -p .clanker`,
   then generate `.clanker/agents.md` — ask the user for the project
   conventions or reconstruct them from the codebase. Never commit the folder.
3. **Put ALL working/debugging artifacts in `.clanker/`** — build logs,
   probe output, throwaway scripts, fix reports, captured test output.
   Never leave them at the repo root.

