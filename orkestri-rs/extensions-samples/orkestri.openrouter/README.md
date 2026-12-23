# OpenRouter

Your [OpenRouter](https://openrouter.ai) account in an Orkestri card: key limits, usage, credits and the models you use.

- **A page app** (`"page"` in the manifest): `page/index.html` opens in a portal card as a local page. Nothing is
  installed or run; the page asks OpenRouter's API directly (it allows any origin).
- **Access keys** (the sliders button) takes an API key and, optionally, a management key. Both stay on this computer, in
  the page's own storage.
- **On top** (`GET /api/v1/key`): what the key spent in its limit's window (a day, a week, a month), the limit, a bar
  (green, yellow, red), what is left and when it resets (midnight UTC; weeks from Monday). A line appears only when
  there is something to say: close to the limit, or the time it runs out at this pace.
- **Week, month, credits** (`/key`, `/credits`): and how many days the credits last at the pace of the last 30 days.
- **Last 30 days** with a management key (`/activity`): a bar a day, today's from the key.
- **Where it went** with a management key (`/activity`, `/keys`): the models or the keys by what they spent; a press on
  a key shows only its models and days.
- **Prices** (`GET /api/v1/models`, public): the models you follow (+), input and output per million tokens.
- Refreshes every 2 minutes while shown (the countdown every 20 s), and with the refresh button. Wears Orkestri's theme
  (`--ork-*`), the system's light or dark one in a plain browser.
- Takes the card's shape: one column while narrow, two from 760 px, three when wide or low.

Not made or endorsed by OpenRouter.
