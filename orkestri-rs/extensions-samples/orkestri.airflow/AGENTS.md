The Airflow card shows an Apache Airflow (2 or 3): its DAGs, their runs as a grid of tasks, logs. The person opens it
(Adicionar › Airflow) and connects it to their Airflow; once the card is linked to you it shows in `orkestri list` as
`Airflow (portal)` and you drive it with one call at a time:

`orkestri portal eval "Airflow" "await ork.<call>"` (a long call: put it in a file and pass `--file call.js`).

Calls (they answer text; the card shows what you do, so the person watches):
- `ork.status()`: connected or not, the Airflow's address and version, what the card shows.
- `ork.dags("text")`: a line per DAG, its id or a tag containing the text (empty: all):
  `id | active/paused | last: <state> <date> | next: <date> | tags: a,b`.
- `ork.runs("dag_id", 5)`: its newest runs (opens the DAG in the card), each run's id, state, date and every task's state.
- `ork.log("dag_id", "run_id", "task_id", try)`: a task's log for that try (1, 2…; a mapped task's copy: a 5th argument,
  its map index).
- `ork.trigger("dag_id", {conf})`: runs it now; answers the new run's id.
- `ork.pause("dag_id", true)` pauses, `false` activates.
- `ork.clear("dag_id", "run_id", "task_id")`: clears the task and the ones after it in that run, so they run again.
- `ork.open("dag_id")`: shows that DAG in the card.

A failure: `ork.runs` to find the failed task, `ork.log` on it, say what broke; fix the DAG's code if it is in the
workspace, then `ork.clear` the task (ask the person first: it runs real work again). Ask before `trigger`, `pause` or
`clear` unless the person asked for it. Never read or fill in the card's user, password or token; not connected yet:
ask the person to fill in the card's form.
