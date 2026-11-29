# Medidor de tokens

A small pill over each agent terminal on the canvas: the conversation's tokens, their cost and the context in use.

- **Where the numbers come from:** the agent's own transcript, read by Orkestri as the summary mode reads it. Claude
  Code: each answer's `usage` (input, cache write, cache read, output), counted once per answer; Codex: its running
  `token_count` totals and its context window.
- **Cost:** Claude models at Anthropic's API prices (cache writes at 1.25 times input). A plan subscription pays
  differently; the figure is what the same tokens cost on the API. Codex shows tokens and context only.
- **Context:** the last request's tokens over the model's window; the bar turns amber past 60 % and red past 85 %.
  Hover the pill for the model and every count.
- A new conversation (`/clear`, `/new`, a session resumed) starts the meter again.
- Nothing runs and nothing is downloaded: the extension only switches the pills on. Disable it to hide them.
