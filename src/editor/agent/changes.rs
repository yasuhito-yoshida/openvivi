use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Change {
    pub item_id: String,
    pub path: PathBuf,
    pub kind: String,
    pub diff: String,
    pub selected: bool,
    pub status: String,
}

impl Change {
    pub fn from_value(value: &serde_json::Value, cwd: &Path, item_id: &str) -> Option<Self> {
        let raw_path = value.get("path")?.as_str()?;
        let path = safe_path(cwd, Path::new(raw_path))?;
        let diff = value.get("diff")?.as_str()?.to_owned();
        if diff.is_empty() {
            return None;
        }
        Some(Self {
            item_id: item_id.to_owned(),
            path,
            kind: value
                .get("kind")
                .and_then(|kind| kind.as_str())
                .unwrap_or("update")
                .to_owned(),
            diff,
            selected: false,
            status: "差分案".into(),
        })
    }
}

pub(super) fn safe_path(root: &Path, path: &Path) -> Option<PathBuf> {
    let root = std::fs::canonicalize(root).ok()?;
    let candidate = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return None;
    }
    let mut cursor = candidate.as_path();
    while cursor.starts_with(&root) && cursor != root.as_path() {
        if let Ok(metadata) = std::fs::symlink_metadata(cursor)
            && metadata.file_type().is_symlink()
        {
            return None;
        }
        let Some(parent) = cursor.parent() else {
            break;
        };
        cursor = parent;
    }
    let resolved = if candidate.exists() {
        std::fs::canonicalize(&candidate).ok()?
    } else {
        let parent = candidate.parent()?;
        std::fs::canonicalize(parent)
            .ok()?
            .join(candidate.file_name()?)
    };
    resolved.starts_with(root).then_some(resolved)
}

pub(super) fn apply_unified(original: &str, diff: &str) -> Result<String, String> {
    let source = original.lines().collect::<Vec<_>>();
    let patch = diff.lines().collect::<Vec<_>>();
    let mut output = Vec::new();
    let mut source_at = 0usize;
    let mut patch_at = 0usize;
    let mut saw_hunk = false;

    while patch_at < patch.len() {
        let line = patch[patch_at];
        if !line.starts_with("@@ ") {
            patch_at += 1;
            continue;
        }
        let old_start = parse_old_start(line)?;
        let target = old_start.saturating_sub(1);
        if target < source_at || target > source.len() {
            return Err("差分の行位置が本文の範囲外です".into());
        }
        output.extend_from_slice(&source[source_at..target]);
        source_at = target;
        patch_at += 1;
        saw_hunk = true;
        while patch_at < patch.len() && !patch[patch_at].starts_with("@@ ") {
            let change = patch[patch_at];
            if let Some(context) = change.strip_prefix(' ') {
                if source.get(source_at).copied() != Some(context) {
                    return Err("差分の前後文脈が現在の文書と一致しません".into());
                }
                output.push(context);
                source_at += 1;
            } else if let Some(removed) = change.strip_prefix('-') {
                if source.get(source_at).copied() != Some(removed) {
                    return Err("削除対象が現在の文書と一致しません".into());
                }
                source_at += 1;
            } else if let Some(added) = change.strip_prefix('+') {
                output.push(added);
            } else if !change.starts_with("\\ No newline") {
                break;
            }
            patch_at += 1;
        }
    }
    if !saw_hunk {
        return Err("対応していない unified diff 形式です".into());
    }
    output.extend_from_slice(&source[source_at..]);
    let mut result = output.join("\n");
    if original.ends_with('\n') && !result.is_empty() {
        result.push('\n');
    }
    Ok(result)
}

fn parse_old_start(header: &str) -> Result<usize, String> {
    let range = header
        .split_whitespace()
        .nth(1)
        .and_then(|range| range.strip_prefix('-'))
        .ok_or_else(|| "差分ヘッダーの旧行位置が不正です".to_owned())?;
    range
        .split(',')
        .next()
        .and_then(|line| line.parse().ok())
        .ok_or_else(|| "差分ヘッダーの旧行位置が不正です".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn unified_diff_applies_only_when_context_matches_and_preserves_trailing_newline() {
        let before = "one\ntwo\nthree\n";
        let diff = "--- a/file.txt\n+++ b/file.txt\n@@ -1,3 +1,3 @@\n one\n-two\n+second\n three";
        assert_eq!(apply_unified(before, diff).unwrap(), "one\nsecond\nthree\n");
        assert!(apply_unified("one\nchanged\nthree\n", diff).is_err());
    }

    #[test]
    fn paths_outside_root_and_symlink_escapes_are_rejected() {
        let root = std::env::temp_dir().join(format!(
            "openvivi-agent-change-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        assert!(
            safe_path(&root, Path::new("src/main.rs"))
                .unwrap()
                .starts_with(&root)
        );
        assert!(safe_path(&root, Path::new("../escape.txt")).is_none());
        let outside = root.with_extension("outside.txt");
        std::fs::write(&outside, "outside").unwrap();
        assert!(safe_path(&root, &outside).is_none());
        std::fs::remove_file(outside).unwrap();
        #[cfg(unix)]
        {
            let link = root.join("outside-link");
            std::os::unix::fs::symlink(root.with_extension("missing"), &link).unwrap();
            assert!(safe_path(&root, &link).is_none());
            std::fs::remove_file(link).unwrap();
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
