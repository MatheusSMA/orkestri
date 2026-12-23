# GitLab

GitLab projects inside an Orkestri card: the last pipelines with their stages and jobs moving live, a job's log, open
merge requests and their pipeline, and retry, cancel or run a manual job when the token allows. Not made or endorsed by
GitLab.

- **A page app** (`"page"` in the manifest, BUGS #396): `page/index.html` opens in a portal card as a local page, no
  server and no program. The page calls GitLab's REST API (`/api/v4`) itself: GitLab answers any origin (CORS `*`, the
  `PRIVATE-TOKEN` header allowed), on gitlab.com and on a self-managed GitLab.
- **Sign-in**: the GitLab address (gitlab.com by default) and a personal access token, `read_api` to watch, `api` to
  retry and cancel; empty for public projects only. The token stays in this page's storage on this computer; a new card
  is offered the last one.
- **Each card watches its own project** (`?card=` in its address) and keeps its last six as Recentes. Projects come
  from Meus (membership), Favoritos (starred) or a search of all of GitLab.
- **Refresh**: every 10 s while a pipeline or the open job runs, else every minute; the refresh button at once.
- **Agents** (`AGENTS.md`): `orkestri portal eval "GitLab" "await ork.jobs()"` reads the latest pipeline's jobs,
  `ork.log(id)` a failed job's log, without the token leaving the page (`page/page.js`, `window.ork`).
- **On top, the newest pipeline**: its state in one word, its stages as a bar each, and, when it failed, a button that
  opens the log of the job that broke. Below, how many of the last ones passed, and one row a pipeline (its number and
  commit in the tooltip); a press opens its jobs.
- It wears Orkestri's theme (`--ork-*`), the system's light or dark one in a plain browser. Links do not leave the card (a GitLab page would replace it).
- Takes the card's shape: one column while narrow; from 760 px the newest pipeline, its stages open, beside the others.
