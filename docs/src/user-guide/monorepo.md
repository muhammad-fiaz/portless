# Monorepo

One `portless.json` at the repo root covers all workspace packages. Portless
discovers packages from `pnpm-workspace.yaml`, or the `"workspaces"` field in
`package.json` (npm, yarn, bun):

```json
{
  "apps": {
    "apps/web": { "name": "myapp" },
    "apps/api": { "name": "api.myapp" }
  }
}
```

```sh
portless                  # from repo root: start all packages with a "dev" script
cd apps/web && portless   # start just one package
portless --script start   # run "start" instead of "dev"
```

The `apps` map is optional and only needed for overrides. Packages not listed
still auto-discover with names inferred from their `package.json`.

## Hostname convention

Each workspace is started as its own named app. The hostname is derived from,
in order of precedence:

1. an explicit `name` in the `apps` map for that relative path;
2. the `name` field in the workspace's `package.json` (npm scope stripped);
3. the workspace directory name.

Each app gets its own route (for example `https://web.localhost` and
`https://api.localhost`) and Portless injects a distinct `PORT` and
`PORTLESS_URL` into each child.

## Workspace globs

`pnpm-workspace.yaml` `packages:` entries and `package.json` `"workspaces"`
support `*`, `?`, and `**` segments, so patterns such as `apps/*`,
`packages/**`, and `packages/*/web` all work. `node_modules`, `.git`,
`.turbo`, and `target` directories are skipped.

## Per-app overrides

The optional `apps` map can rename a workspace or choose a non-default script:

```json
{
  "apps": {
    "apps/web": { "name": "frontend", "script": "dev" },
    "apps/api": { "name": "api", "script": "start" }
  }
}
```

## Turborepo

For turborepo projects, use Portless as the dev script and the real command
in a separate script:

```json
{
  "scripts": {
    "dev": "portless",
    "dev:app": "next dev"
  },
  "portless": { "name": "myapp", "script": "dev:app" }
}
```

`pnpm dev` at the root runs turbo, which runs Portless in each package.
Portless detects the package manager and runs `pnpm run dev:app` through the
proxy. No `turbo.json` changes are needed.

People without Portless installed can run `pnpm run dev:app` directly.
