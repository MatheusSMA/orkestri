An Uptime card shows an Uptime Kuma status page: is the site, the API, the AI up or down.

- `orkestri card create uptime "Formify"` makes one beside you; `orkestri card write "Formify" '{"url":"https://status.example.com/status/formify"}'` sets its status page (the public page's address).
- `orkestri card read "Formify"`: `status.monitors` [{name, status: 1 up, 0 down, 2 pending, 3 maintenance, uptime24, ping, msg, beats}], `status.checkedAt`, `status.error`.
- The card reads the page every minute and tells the person when a monitor goes down. When one is down, read its `msg`, then look at the service (logs, the site, the API) and say what you found.
