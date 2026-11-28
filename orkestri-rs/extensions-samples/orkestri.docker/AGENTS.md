The Docker card linked to you shows in `orkestri list` as `Docker (app)` (or the name it was given). Drive Docker with
`orkestri code` and that name; each op runs the computer's `docker` command and answers its output (30 s at most):

- `orkestri code "Docker" ps`: every container, a line each: name, status, image, ports, compose project.
- `orkestri code "Docker" logs <container> [lines]`: its last lines (100 by default), stdout and stderr together.
- `orkestri code "Docker" start|stop|restart <container>`: answers `started <container>`.
- `orkestri code "Docker" exec <container> <command…>`: runs it in the container, not interactive (no TTY, no stdin),
  e.g. `exec api-1 sh -c "ls /app"`; answers its output, an error when it exits non-zero.
- `orkestri code "Docker" images`: repository:tag, id, size, age. `stats`: CPU and memory of each running container.

A container is named by its name or id. Removing containers and images is the person's, in the card (a second press
confirms); do not do it with `docker` yourself unless asked.
