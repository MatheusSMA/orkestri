# Stripe

Your [Stripe](https://stripe.com) account in an Orkestri card: today's sales, what needs you, the money and the latest
payments.

- **A page app** (`"page"` in the manifest): `page/index.html` opens in a portal card as a local page. Nothing is
  installed or run; the page asks Stripe's API directly (it allows any origin).
- **It only reads.** Every call is a `GET`, and the page refuses a live secret key (`sk_live_`), which could move money.
- **Access key** (the sliders button): a restricted key (`rk_live_` or `rk_test_`; a test secret key works too) with
  custom permissions, Read on `balance_read`, `charge_read`, `subscription_read` and `dispute_read`. It stays on this
  computer, in the page's own storage. With one missing, its part is left out and the page names the permission.
- **On top** (`GET /v1/balance_transactions`): today's sales, before Stripe's fees and refunds, beside yesterday's.
- **What needs you**, only when there is something: disputes to answer and by when (`/v1/disputes`), subscriptions
  whose payment is late (`/v1/subscriptions`). A press opens Stripe there.
- **This month, subscriptions, balance** (`/v1/balance`): subscriptions as Stripe counts monthly recurring revenue,
  active and past due, no trials and no metered prices; discounts and tiered prices are not counted.
- **Last 30 days**: a bar a day, in this computer's time, and what was refunded.
- **Latest payments** (`/v1/charges`): who, how much, and why one failed. A press opens it in Stripe.
- More than one currency: buttons on top pick which one to show; nothing is converted.
- Refreshes every 2 minutes while shown (subscriptions every 10) and with the refresh button. It reads 1000 entries of
  a list at most; past that, the month says so. Wears Orkestri's theme (`--ork-*`), the system's in a plain browser.
- Takes the card's shape: one column while narrow, two from 760 px, three when wide or low.

Not made or endorsed by Stripe.
