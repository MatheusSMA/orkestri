# Uptime

A card that reads an [Uptime Kuma](https://github.com/louislam/uptime-kuma) status page from outside: the Kuma you
run on your server watches the site, the API, the AI; the card shows each monitor (up, down, pending, maintenance), its
24 h uptime, ping and last beats, every minute, and tells you when one goes down. Nothing runs on this computer: the
card asks the page's public API (`/api/status-page/<slug>` and `/api/status-page/heartbeat/<slug>`).

Adicionar › Uptime, paste the status page's address (`https://…/status/<name>`), Enter. Linked agents read it with
`orkestri card read` (`AGENTS.md`).
