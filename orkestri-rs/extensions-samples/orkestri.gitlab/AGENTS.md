GitLab shows a GitLab project's pipelines, jobs and merge requests. Use it to watch CI after a push and to read why a job
failed, without a token of your own: the card's page holds the person's sign-in.

- `orkestri app "GitLab"`: its card beside you, linked (the same card again). It shows in `orkestri list` as a portal.
  If it asks for a sign-in, tell the person to enter the address and a token in the card; never ask for the token.
- `orkestri portal eval "GitLab" "await ork.<call>"` runs one call and prints the answer.

Calls (all async):
- `ork.project("group/name")`: the project this card watches (a numeric id works too); `ork.project()` answers the current one.
- `ork.pipelines(5, "main")`: the last pipelines, a line each: `id #iid status ref sha source created_at` (ref optional).
- `ork.jobs(id)`: a pipeline's jobs (the latest pipeline without an id), a line each: `id stage name status duration`.
  It also opens that pipeline in the card so the person sees it.
- `ork.log(jobId, 120)`: the last lines of a job's log, plain text.
- `ork.mrs()`: open merge requests: `!iid pipeline-status pipeline-id source -> target title`.
- `ork.retry(id)`, `ork.cancel(id)`: a pipeline; `ork.retry(jobId, "job")`, `ork.cancel(jobId, "job")`: a job. Need a
  token with the `api` scope (else "Sem permissão").

After a push: `ork.pipelines(1, "<branch>")`, then `ork.jobs(<its id>)` every 20-30 s until no job is `running` or `pending`. For a
`failed` job (not `(allowed)`), read `ork.log(<id>)`, fix the cause, push again. Retry only a job that failed for a
flaky reason (a runner or network error), and say so.
