# Agent usage limits

The rings in the canvas's bottom-right corner and their box ("Uso dos Agentes"; Settings › Agentes › Uso) show the plan
limits of the agents that report them. The numbers come from the core (`crates/core/src/usage.rs`); nothing is
estimated.

## When an agent shows

- An agent is **present** in a profile when a terminal of its type exists in any workspace (its `agentType`, else the
  program of its command), or when its CLI already ran in this profile (the files below exist). An absent agent is not
  read, its service is not asked and no thread runs for it.
- A present agent **shows** only when it has data (at least one window of one meter).
- When no agent can show anything the corner draws nothing and the setting is off and disabled with the hint "Nada para
  mostrar"; it turns on by itself once one can. A person who switched it off keeps it off.

## Sources

| Agent | Where its limits come from | Present when |
| --- | --- | --- |
| Claude Code | its status line (`orkestri usage-statusline`, installed in the profile's `.claude/settings.json`), its `/usage` cache in `.claude.json`, and its usage endpoint with the person's own sign-in (every 5 minutes at most) | a Claude Code terminal, or `.claude.json` / `orkestri-usage.json` in the profile's `.claude` |
| Codex | the `rate_limits` of its session logs, else its own `codex app-server` (`account/rateLimits/read`, every 5 minutes at most) | a Codex terminal, or `sessions` in CODEX_HOME |
| Antigravity CLI (`agy`) | the `quota` of its status line payload ([docs](https://antigravity.google/docs/cli/statusline/)): the same bridge, installed in the profile's `.gemini/antigravity-cli/settings.json` with `stack_with_default`, keeps each bucket's `remaining_fraction` and `reset_time` in `orkestri-usage.json` beside it. A meter per family of buckets (`gemini-weekly` and `gemini-5h` are "Gemini"); no request of its own | an Antigravity terminal, or that `orkestri-usage.json` |

A status line of the person's own is never replaced; then that agent's limits come only from its other sources.

## Not supported (no honest source)

- **Antigravity IDE** (the desktop app): its quota is only in its local language server's undocumented `GetUserStatus`
  call, which needs a token read from another process's command line. Not used.
- **Antigravity CLI `agy -p "/usage" --output-format json`**: answers without a turn, but the shape of its JSON is not
  documented; it can replace the status line source once it is.
- **Gemini CLI**: its quota shows only in its own footer and `/stats model`; it has no status line command or file to
  read without a request of Orkestri's own to Google with its login. Not shown.
- **OpenCode**: limits belong to the provider it runs; its own `/api/experimental/usage/limits` covers only OpenCode Go and
  Console budgets, from a running OpenCode server. Not shown.
