# Airflow

Your [Apache Airflow](https://airflow.apache.org/) in an Orkestri card: Airflow 2 (REST API v1) or Airflow 3 (API v2),
found on its own.

- **DAGs**: the ones that need a look first (running, failed, active, then paused), each with its state, its last 8 runs
  as coloured bars, the last and next run as "há 5 min", "em 2 h", a button to run it now (with an optional JSON conf)
  and a switch to pause it. Tabs show only the running, failed or paused ones; the search finds a name or a tag.
- **A DAG**: how its last run went in one word, how many of the last ones worked, how long it takes, when it runs next.
  When the last run failed, a button opens the log of the task that broke.
- Then its newest runs as a grid of its tasks (upstream first, oldest run on the left), coloured by state. A press on a
  cell shows the task, its log per try, and **Rodar de novo** (clears the task and the ones after it, so they run again;
  a second press confirms).
- **Refreshes itself** every 5 s while runs are going, every 30 s otherwise.
- **Agents**: a terminal linked to the card drives it with `orkestri portal eval "Airflow" "await ork.dags()"` and the
  other calls of `AGENTS.md`.
- It wears Orkestri's theme (`--ork-*`), the system's light or dark one in a plain browser.

Connecting: the Airflow's address, then a user and password (Airflow 2: basic auth, which needs
`airflow.api.auth.backend.basic_auth` in `[api] auth_backends`; Airflow 3: the card asks `/auth/token` for a token
with them and asks again when it expires) or a token of your own (`Authorization: Bearer`). Each card keeps its own
connection in the card's page storage, on this computer only. No Airflow yet: the setup screen gives the Docker command
of a test one (`apache/airflow:latest standalone` with the example DAGs on http://localhost:8080; user `admin`, its
password in `docker logs`).

## How it works

Airflow's API sends no CORS headers, so a page cannot call it from the card. The card is a web app: `server.py`
(Python's standard library only) listens on 127.0.0.1, serves `page/index.html` and forwards `/af/api/...` and
`/af/auth/token` to the address the page names (`X-Airflow`). It answers only requests carrying the card's token
(`${token}`, in the card's address) and its own `Host`, so another site's page cannot use it. Python: the computer's
Python 3 when it has one on PATH, else the official embeddable Python 3.14.11 from python.org (12.7 MB, pinned
sha256).
- Takes the card's shape: one column while narrow; a DAG's state beside its grid from 760 px, the list in two columns from 1100.

Not made or endorsed by the Apache Software Foundation. Apache Airflow and Airflow are trademarks of the Apache Software
Foundation.
