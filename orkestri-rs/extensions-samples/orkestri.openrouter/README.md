# OpenRouter

Your [OpenRouter](https://openrouter.ai) account in an Orkestri card: key limits, usage, credits and the models you use.

- **A page app** (`"page"` in the manifest): `page/index.html` opens in a portal card as a local page. Nothing is
  installed or run; the page asks OpenRouter's API directly (it allows any origin).
- **⚙** takes an API key and, optionally, a management key. Both stay on this computer, in the page's own storage.
- **With the API key** (`GET /api/v1/key`, `/credits`): the key's limit and reset, what is left, usage in total, today,
  this week and this month, free-model requests today, budget, expiry, and the account's credits.
- **With a management key** (`GET /api/v1/keys`, `/activity`): every key with its spend, limit and last use, and the
  models used in the last 30 completed UTC days (requests, tokens, cost), for all keys or one (pick it in the list or
  press its row).
- **Pinned models** (`GET /api/v1/models`, public): pin the models you use (📌 in the usage list, or by id) to see their
  price per million tokens and context.
- Refreshes every 5 minutes while shown, and with ↻. Follows the system's light or dark theme.

Not made or endorsed by OpenRouter.
