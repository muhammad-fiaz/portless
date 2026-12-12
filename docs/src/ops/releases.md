# Releases

We use [GitHub Releases](https://github.com/muhammad-fiaz/portless/releases)
as the canonical changelog. Each release includes auto-generated release notes
from the commit history.

## Versioning

We follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html). We are
currently pre-1.0 (`0.0.x`), so breaking changes bump the minor version
(0.1, 0.2, ...). Once we reach 1.0, breaking changes will bump the major
version.

## Release process

The release process is fully automated via
[`.github/workflows/release.yml`](https://github.com/muhammad-fiaz/portless/blob/main/.github/workflows/release.yml):

1. Bump version in `Cargo.toml`.
2. Commit: `git commit -m "release: v0.X.Y"`.
3. Tag: `git tag -s v0.X.Y -m "v0.X.Y"`.
4. Push: `git push origin main --tags`.
5. CI creates a GitHub release with auto-generated notes.
