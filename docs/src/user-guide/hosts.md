# `portless hosts`

```sh
portless hosts sync     # add current routes to /etc/hosts
portless hosts clean    # remove Portless entries from /etc/hosts
```

Auto-sync is **on** by default. Set `PORTLESS_SYNC_HOSTS=0` to disable.

## Why this exists

Some platforms (Safari, certain Linux distros) do not resolve `*.localhost` to
`127.0.0.1` automatically. Portless writes a single block to `/etc/hosts` bounded by
`# >>> portless >>> begin` and `# <<< portless <<< end` markers, so it is
easy to identify and remove our entries.

## Block format

```
# >>> portless >>> begin
127.0.0.1 myapp.localhost
127.0.0.1 api.myapp.localhost
# <<< portless <<< end
```

The block is regenerated on every route change, so it always reflects the
current set of registered hostnames.
