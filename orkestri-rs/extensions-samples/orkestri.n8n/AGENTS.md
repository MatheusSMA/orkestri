An n8n card linked to you shows in `orkestri list` among the portals, `n8n (http://127.0.0.1:<port>/)`; drive n8n
with `orkestri code` and that name (`orkestri portal` still works on its page):

- `orkestri code "n8n" workflows` lists them, one per line: `<id>  <name>`, `(published)` when active.
- `orkestri code "n8n" create --file wf.json` creates a workflow from n8n's JSON (`name`, `nodes`, `connections`)
  and answers `created <id>  <name>`. The person sees it in the card.
- `orkestri code "n8n" run <id|name>` runs it from its Manual Trigger and waits up to 25 s: `execution <id> of <name>:
  success`, then the last node's items as JSON, or `error in <node>: <message>`.
- `orkestri code "n8n" run <id|name> --file input.json` gives the JSON to a workflow that starts with a Webhook node:
  its body for POST (query for GET); also shows what the webhook answered. A Manual Trigger takes no input.
- `orkestri code "n8n" executions` the last 10 (`<id>  <workflow>  <status>  <started>  <ms>`); `executions <id>`
  one of them with its result or error; `executions <workflow id|name>` that workflow's last 10.
- `orkestri code "n8n" activate <id|name>` publishes it (its triggers run it), `deactivate` stops that.

A workflow card (Workflow do n8n) linked to you shows in `orkestri list` as `<workflow name> (app)`: the same ops on
that workflow without naming it, `orkestri code "<name>" run [--file input.json]`, `executions`, `activate`,
`deactivate`, and `item` (its state as JSON: published, last execution).

Blocks: n8n's nodes on the canvas; a chain of linked blocks is one workflow (made once, then updated in place). A
block linked to you shows as `Linked: <block> (block: <its chain>)`; every block of the chain answers to its name:

- `orkestri code "<block>" read` its node, parameters, credentials, last output; `params` the parameters its form
  shows now, `name (type) = value [options]`.
- `set <parameter> <value>` (JSON or text; `a.b` for a nested one; an expression is `={{ $json.x }}`; JSON by
  `--file`), `name <new name>`, `credential <type> <id|name>` (one of n8n's credentials).
- `add <node type or name> [name]` a block after it, linked; `link <block> [output] [input]`, `unlink <block>`;
  `types [search]` n8n's node types.
- `run` runs the chain's workflow: each block's status, item count, time and items.
- On the n8n card or a workflow card: `block <node type> [name]` makes a block linked to you; on a workflow card
  `blocks` lays that workflow out as blocks linked to you.

Pass JSON with `--file` (PowerShell strips the quotes of inline JSON). n8n runs only on this computer (127.0.0.1): a
published Webhook is also reachable at `http://127.0.0.1:<port>/webhook/<path>` (the card's address), and an MCP
Server Trigger node exposes a workflow as an MCP server at `/mcp/<path>`. You never see n8n's API key or password:
Orkestri keeps them.
