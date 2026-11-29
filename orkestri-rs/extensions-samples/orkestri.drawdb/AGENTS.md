drawDB is a database diagram editor. Draw in it so the person watches: open it beside you, then add to it.

- `orkestri app "drawDB"`: its card beside you, linked (the same card again). It shows in `orkestri list` as a portal.
- `orkestri portal eval "drawDB" "ork.<call>"` runs one call in it and prints the answer. Put a long call in a file
  and pass `--file schema.js` (shells strip quotes). In a file with several calls, `await` each one.

Calls (each answers a short text; a problem answers `error: ...`):
- `ork.sql("CREATE TABLE ...; ...", "postgres")`: SQL DDL through drawDB's importer; adds its tables and foreign keys
  below what is drawn. Dialects: `postgres`, `mysql`, `mariadb`, `sqlite`, `mssql`, `oracle` (default `postgres`).
- `ork.addTable({"name":"users","fields":[{"name":"id","type":"INT","primary":true},{"name":"email","type":"VARCHAR(200)","notNull":true,"unique":true}]})`
  (also `increment`, `default`, `comment`; table `x`, `y`, `color`).
- `ork.addRelation({"from":"posts.user_id","to":"users.id"})`: a foreign key, from the referencing field.
- `ork.list()`: tables (fields with PK, NN, UQ) and relationships, a line each.
- `ork.exportSql("postgres")`: the diagram as SQL (any dialect above).
- `ork.json()`: the diagram as drawDB JSON (write it to a file to keep it); `ork.load(json)` replaces the diagram.
- `ork.clear()`: empties it.

The diagram is generic (no fixed database): write portable types (`INT`, `BIGINT`, `VARCHAR(n)`, `TEXT`, `BOOLEAN`,
`TIMESTAMP`, `DECIMAL(p,s)`); a dialect-only type such as `SERIAL` comes in as `BLOB`. Add a few tables at a time so
the person sees the diagram grow; `ork.list()` before changing what is there.
