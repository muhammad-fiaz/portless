# `portless list`

```sh
portless list
```

Shows active routes and their assigned ports:

```
HOSTNAME                          PORT       PID  COMMAND
api.localhost                     3001     12345  npm run dev
web.localhost                     3000     12346  next dev
```

Aliases show `<alias>` in the command column. Use `portless proxy status` for
proxy state and `portless doctor` for environment diagnostics.
