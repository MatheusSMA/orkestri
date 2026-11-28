An SSH card (one remote computer) linked to you shows in `orkestri list` as `<its name> (app)`, the name being its
`~/.ssh/config` host or `user@host[:port]`. Drive it with `orkestri code "<card name>" <op>`. Key login only (no
password prompts); local paths are from your folder.

- `orkestri code "docker-wsl" run "uname -a"`: runs the command there (non-interactive, no tty) and answers its output
  (stdout, then stderr), the last 200 lines, then `exit <code>`. 25 s at most: start a long job in the background
  (`run "nohup make > build.log 2>&1 &"`) and read its log later.
- `orkestri code "docker-wsl" put dist/app.tar.gz /tmp/app.tar.gz`: copies a file or folder there (scp);
  `get /var/log/syslog syslog.txt` copies one here. Answers `copied … (N bytes)`.
- `orkestri code "docker-wsl" info`: whether it answers, `user@host:port`, system, kernel, uptime, load, memory, disk.

Quote the remote command as one argument. A computer that refuses key login answers `it takes no key login`: tell the
person (the card shows the commands that set up a key); never ask for or type a password. A card with no computer yet
says so: the person types its address in the card.
