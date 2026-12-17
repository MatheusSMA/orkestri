# OpenRouter

Your [OpenRouter](https://openrouter.ai) account in an Orkestri card: key limits, usage, credits and the models you use.

- **A page app** (`"page"` in the manifest): `page/index.html` opens in a portal card as a local page. Nothing is
  installed or run; the page asks OpenRouter's API directly (it allows any origin).
- **⚙** takes an API key and, optionally, a management key. Both stay on this computer, in the page's own storage.
- **At a glance** (`GET /api/v1/key`): the key's spend in its limit's window (a day, a week, a month) as a ring against
  the limit, green, yellow then red; what is left; when it resets (midnight UTC; weeks from Monday) with a countdown;
  for a daily limit, what the day closes at at this pace and when it would run out.
- **Tiles** (`/key`, `/credits`): this week and month, the account's credits and how many days they last at the pace of
  the last 30 days, free-model requests today, expiry.
- **A bar a day** with a management key (`/activity`): the last 30 days' spend, today's from the key.
- **With a management key** (`GET /api/v1/keys`, `/activity`): every key with its spend, limit and last use, and the
  models used in the last 30 completed UTC days (requests, tokens, cost), for all keys or one (pick it in the list or
  press its row).
- **Pinned models** (`GET /api/v1/models`, public): pin the models you use (📌 in the usage list, or by id) to see their
  price per million tokens and context.
- Refreshes every 2 minutes while shown (the countdown every 20 s), and with ↻. Wears Orkestri's theme (`--ork-*`), the
  system's light or dark one in a plain browser. Keys, models and pinned models fold away; the card remembers which.

Not made or endorsed by OpenRouter.
