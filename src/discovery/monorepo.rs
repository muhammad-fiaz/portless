//! Monorepo detection and workspace enumeration.

use crate::common::Result;
use crate::config::portless_json::PackageJsonShape;
use saphyr::LoadableYamlNode;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Detected monorepo / workspace kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MonorepoKind {
    /// pnpm workspace (`pnpm-workspace.yaml`).
    Pnpm,
    /// npm workspaces (`workspaces` in package.json).
    Npm,
    /// yarn workspaces (`workspaces` in package.json, `yarn.lock` present).
    Yarn,
    /// bun workspaces (`workspaces` in package.json, `bun.lock` present).
    Bun,
}

impl MonorepoKind {
    /// Detect the monorepo kind in a directory.
    pub async fn detect(dir: &Path) -> Result<Self> {
        async fn exists(p: &Path) -> bool {
            tokio::fs::try_exists(p).await.unwrap_or(false)
        }
        if exists(&dir.join("pnpm-workspace.yaml")).await {
            return Ok(Self::Pnpm);
        }
        if exists(&dir.join("yarn.lock")).await && exists(&dir.join("package.json")).await {
            return Ok(Self::Yarn);
        }
        if (exists(&dir.join("bun.lock")).await || exists(&dir.join("bun.lockb")).await)
            && exists(&dir.join("package.json")).await
        {
            return Ok(Self::Bun);
        }
        if exists(&dir.join("package.json")).await {
            let bytes = tokio::fs::read(dir.join("package.json")).await?;
            if let Ok(parsed) = serde_json::from_slice::<PackageJsonShape>(&bytes)
                && parsed.workspaces.is_some()
            {
                return Ok(Self::Npm);
            }
        }
        Err(crate::common::Error::Config("not a monorepo".into()))
    }

    /// Load the list of workspace globs.
    pub async fn globs(&self, dir: &Path) -> Result<Vec<String>> {
        match self {
            Self::Pnpm => {
                let bytes = tokio::fs::read(dir.join("pnpm-workspace.yaml")).await?;
                let text = std::str::from_utf8(&bytes).map_err(|e| {
                    crate::common::Error::Config(format!("pnpm-workspace.yaml: {e}"))
                })?;
                let docs = saphyr::Yaml::load_from_str(text).map_err(|e| {
                    crate::common::Error::Config(format!("pnpm-workspace.yaml: {e}"))
                })?;
                let Some(root) = docs.first() else {
                    return Ok(vec![]);
                };
                let Some(packages) = root.as_mapping_get("packages").and_then(|v| v.as_vec())
                else {
                    return Ok(vec![]);
                };
                Ok(packages
                    .iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect())
            }
            Self::Npm | Self::Yarn | Self::Bun => {
                let bytes = tokio::fs::read(dir.join("package.json")).await?;
                let parsed: PackageJsonShape = serde_json::from_slice(&bytes)?;
                Ok(parsed
                    .workspaces
                    .map(|w| w.patterns().to_vec())
                    .unwrap_or_default())
            }
        }
    }
}

/// A discovered workspace package.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    /// Path relative to the workspace root (with forward slashes).
    pub rel_path: String,
    /// Absolute path to the package directory.
    pub absolute: PathBuf,
    /// Package name (from package.json).
    pub name: Option<String>,
    /// Available scripts.
    pub scripts: std::collections::BTreeMap<String, String>,
}

impl Workspace {
    /// Enumerate workspaces.
    ///
    /// Supports the glob syntax used by npm/yarn/bun workspaces and pnpm
    /// `packages:` entries: `*` (one segment), `?` (one character), and `**`
    /// (any number of segments). Directories named `node_modules`, `.git`, and
    /// `target` are skipped, and traversal is bounded to avoid pathological
    /// trees.
    pub async fn discover(dir: &Path, kind: MonorepoKind) -> Result<Vec<Workspace>> {
        let globs = kind.globs(dir).await?;
        if globs.is_empty() {
            return Ok(vec![]);
        }
        const MAX_DEPTH: usize = 12;
        let mut out = Vec::new();
        let mut stack: Vec<(PathBuf, usize)> = vec![(dir.to_path_buf(), 0)];
        while let Some((current, depth)) = stack.pop() {
            if depth > MAX_DEPTH {
                continue;
            }
            let mut rd = match tokio::fs::read_dir(&current).await {
                Ok(rd) => rd,
                Err(_) => continue,
            };
            while let Some(entry) = rd.next_entry().await? {
                let p = entry.path();
                if !p.is_dir() {
                    continue;
                }
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if matches!(name.as_ref(), "node_modules" | ".git" | "target" | ".turbo") {
                    continue;
                }
                let rel = p
                    .strip_prefix(dir)
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                if globs.iter().any(|g| glob_matches(g, &rel)) {
                    let pkg = p.join("package.json");
                    if tokio::fs::try_exists(&pkg).await.unwrap_or(false) {
                        let bytes = tokio::fs::read(&pkg).await?;
                        if let Ok(parsed) = serde_json::from_slice::<PackageJsonShape>(&bytes) {
                            out.push(Workspace {
                                rel_path: rel.clone(),
                                absolute: p.clone(),
                                name: parsed.name,
                                scripts: parsed.scripts,
                            });
                        }
                    }
                }
                // Continue descending: `**` patterns may match deeper
                // directories even when this one is not itself a workspace.
                stack.push((p, depth + 1));
            }
        }
        out.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
        Ok(out)
    }
}

/// Match a workspace glob pattern against a `/`-separated relative path.
pub fn glob_matches(pattern: &str, path: &str) -> bool {
    let pattern = pattern.trim().trim_end_matches('/');
    let pat: Vec<&str> = pattern.split('/').filter(|s| !s.is_empty()).collect();
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    match_segments(&pat, &segs)
}

fn match_segments(pat: &[&str], segs: &[&str]) -> bool {
    match pat.first() {
        None => segs.is_empty(),
        Some(&"**") => {
            // `**` matches zero or more path segments.
            (0..=segs.len()).any(|i| match_segments(&pat[1..], &segs[i..]))
        }
        Some(p) => {
            if let Some((seg, rest)) = segs.split_first() {
                match_segment(p, seg) && match_segments(&pat[1..], rest)
            } else {
                false
            }
        }
    }
}

/// Match a single path segment against a glob segment (`*` and `?`).
fn match_segment(pattern: &str, value: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let v: Vec<char> = value.chars().collect();
    fn go(p: &[char], v: &[char]) -> bool {
        match p.first() {
            None => v.is_empty(),
            Some('*') => (0..=v.len()).any(|i| go(&p[1..], &v[i..])),
            Some('?') => !v.is_empty() && go(&p[1..], &v[1..]),
            Some(c) => v.first().is_some_and(|x| x == c) && go(&p[1..], &v[1..]),
        }
    }
    go(&p, &v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[tokio::test]
    async fn pnpm_workspace_enumeration() {
        let dir = TempDir::new().unwrap();
        std::fs::create_dir_all(dir.path().join("apps/web")).unwrap();
        std::fs::create_dir_all(dir.path().join("apps/api")).unwrap();
        std::fs::write(
            dir.path().join("apps/web/package.json"),
            r#"{"name": "@x/web", "scripts": {"dev": "next dev"}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("apps/api/package.json"),
            r#"{"name": "@x/api", "scripts": {"dev": "node server.js"}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("pnpm-workspace.yaml"),
            "packages:\n  - 'apps/*'\n",
        )
        .unwrap();
        let kind = MonorepoKind::detect(dir.path()).await.unwrap();
        assert_eq!(kind, MonorepoKind::Pnpm);
        let ws = Workspace::discover(dir.path(), kind).await.unwrap();
        assert_eq!(ws.len(), 2);
    }

    #[tokio::test]
    async fn npm_workspaces() {
        let dir = TempDir::new().unwrap();
        std::fs::create_dir_all(dir.path().join("packages/a")).unwrap();
        std::fs::write(
            dir.path().join("packages/a/package.json"),
            r#"{"name": "a"}"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"workspaces": ["packages/*"]}"#,
        )
        .unwrap();
        let kind = MonorepoKind::detect(dir.path()).await.unwrap();
        assert_eq!(kind, MonorepoKind::Npm);
        let ws = Workspace::discover(dir.path(), kind).await.unwrap();
        assert_eq!(ws.len(), 1);
    }

    #[test]
    fn glob_matching() {
        assert!(glob_matches("apps/*", "apps/web"));
        assert!(!glob_matches("apps/*", "apps/web/nested"));
        assert!(glob_matches("packages/**", "packages/a/b"));
        assert!(glob_matches("packages/**/web", "packages/a/b/web"));
        assert!(glob_matches("app?", "app1"));
        assert!(!glob_matches("app?", "app12"));
        assert!(glob_matches("apps/*", "apps/web/"));
    }

    #[tokio::test]
    async fn nested_glob_enumeration() {
        let dir = TempDir::new().unwrap();
        std::fs::create_dir_all(dir.path().join("packages/a/web")).unwrap();
        std::fs::write(
            dir.path().join("packages/a/web/package.json"),
            r#"{"name": "web", "scripts": {"dev": "vite"}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"workspaces": ["packages/**"]}"#,
        )
        .unwrap();
        let kind = MonorepoKind::detect(dir.path()).await.unwrap();
        let ws = Workspace::discover(dir.path(), kind).await.unwrap();
        assert_eq!(ws.len(), 1);
        assert_eq!(ws[0].rel_path, "packages/a/web");
    }
}
