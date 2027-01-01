//! Static checks that keep the specification set navigable and reviewable.
//! This intentionally uses only the standard library so it runs in the normal
//! `cargo test` gate without adding a Markdown parser dependency.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn markdown_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let entries =
        fs::read_dir(dir).unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(markdown_files(&path));
        } else if path.extension().is_some_and(|ext| ext == "md") {
            files.push(path);
        }
    }
    files.sort();
    files
}

fn markdown_links(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices("](").filter_map(|(start, _)| {
        let target_start = start + 2;
        let tail = &text[target_start..];
        let end = tail.find(')')?;
        let target = tail[..end].trim().trim_matches('<').trim_matches('>');
        (!target.is_empty()).then_some(target)
    })
}

fn markdown_images(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices("![").filter_map(|(start, _)| {
        let tail = &text[start + 2..];
        let close = tail.find("](")?;
        let target_start = close + 2;
        let end = tail[target_start..].find(')')? + target_start;
        Some(
            tail[target_start..end]
                .trim()
                .trim_matches('<')
                .trim_matches('>'),
        )
    })
}

fn anchor_slug(heading: &str) -> String {
    let heading = heading.trim().trim_start_matches('#').trim();
    let heading = heading.split(" {#").next().unwrap_or(heading);
    let mut slug = String::new();
    let mut previous_dash = false;
    for ch in heading.chars().flat_map(char::to_lowercase) {
        if ch.is_alphanumeric() || ch == '_' || ch == '-' {
            slug.push(ch);
            previous_dash = ch == '-';
        } else if ch.is_whitespace() && !previous_dash && !slug.is_empty() {
            slug.push('-');
            previous_dash = true;
        }
    }
    slug.trim_matches('-').to_string()
}

fn headings(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter(|line| line.starts_with('#'))
        .map(anchor_slug)
        .collect()
}

#[test]
fn every_spec_markdown_file_is_indexed() {
    let root = root();
    let index_path = root.join("spec/README.md");
    let index = fs::read_to_string(&index_path).expect("spec/README.md must exist");
    let indexed: BTreeSet<_> = markdown_links(&index)
        .filter_map(|target| {
            let (path, _) = target.split_once('#').unwrap_or((target, ""));
            path.strip_prefix("./").or(Some(path))
        })
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect();

    let actual: BTreeSet<_> = markdown_files(&root.join("spec"))
        .into_iter()
        .filter_map(|path| {
            path.strip_prefix(root.join("spec"))
                .ok()?
                .to_str()
                .map(str::to_owned)
        })
        .filter(|path| path != "README.md")
        .collect();

    let missing: Vec<_> = actual.difference(&indexed).cloned().collect();
    assert!(
        missing.is_empty(),
        "spec/README.md does not index: {missing:?}"
    );
}

#[test]
fn local_markdown_links_and_anchors_resolve() {
    let root = root();
    let mut errors = Vec::new();
    let mut docs = markdown_files(&root.join("spec"));
    docs.extend(markdown_files(&root.join("docs")));
    docs.push(root.join("README.md"));

    for source in docs {
        let Ok(contents) = fs::read_to_string(&source) else {
            continue;
        };
        for target in markdown_links(&contents) {
            if target.starts_with(['#', '/'])
                || target.contains("://")
                || target.starts_with("mailto:")
            {
                continue;
            }
            let (path_part, anchor) = target.split_once('#').unwrap_or((target, ""));
            let destination = if path_part.is_empty() {
                source.clone()
            } else {
                source.parent().unwrap_or(&root).join(path_part)
            };
            if !destination.is_file() {
                errors.push(format!("{} -> missing {}", source.display(), target));
                continue;
            }
            if !anchor.is_empty() {
                match fs::read_to_string(&destination) {
                    Ok(contents) if headings(&contents).contains(anchor) => {}
                    Ok(_) => errors.push(format!(
                        "{} -> missing anchor #{anchor} in {}",
                        source.display(),
                        destination.display()
                    )),
                    Err(error) => errors.push(format!(
                        "{} -> cannot read {}: {error}",
                        source.display(),
                        destination.display()
                    )),
                }
            }
        }
    }
    assert!(
        errors.is_empty(),
        "broken local Markdown references:\n{}",
        errors.join("\n")
    );
}

#[test]
fn markdown_images_are_present_and_local() {
    let root = root();
    let mut docs = markdown_files(&root.join("spec"));
    docs.extend(markdown_files(&root.join("docs")));
    docs.push(root.join("README.md"));

    let mut errors = Vec::new();
    for source in docs {
        let Ok(contents) = fs::read_to_string(&source) else {
            continue;
        };
        for target in markdown_images(&contents) {
            if target.starts_with(['#', '/'])
                || target.contains("://")
                || target.starts_with("mailto:")
            {
                continue;
            }
            let path = target.split('#').next().unwrap_or(target);
            if path.is_empty() {
                continue;
            }
            let destination = source.parent().unwrap_or(&root).join(path);
            if !destination.is_file() {
                errors.push(format!(
                    "{} -> missing image/reference {target}",
                    source.display()
                ));
            }
        }
    }
    assert!(
        errors.is_empty(),
        "missing local Markdown images/references:\n{}",
        errors.join("\n")
    );
}

#[test]
fn specification_index_classifies_reference_material() {
    let index_path = root().join("spec/README.md");
    let index = fs::read_to_string(&index_path).expect("spec/README.md must exist");
    for required in [
        "基本仕様",
        "機能仕様",
        "調査・根拠資料",
        "図・確認用サンプル",
    ] {
        assert!(
            index.contains(required),
            "spec index is missing section {required:?}"
        );
    }
    for required in [
        "test-strategy.md",
        "vivi-compat-investigation.md",
        "dialog-investigation.md",
        "markdown-demo.md",
    ] {
        assert!(
            index.contains(required),
            "spec index does not classify {required}"
        );
    }
}

#[test]
fn menu_spec_preserves_menu_and_internal_command_id_namespaces() {
    let menu = fs::read_to_string(root().join("spec/menu.md")).expect("spec/menu.md must exist");
    assert!(menu.contains("M09"), "menu spec must retain M09");
    assert!(
        menu.contains("48"),
        "menu spec must document Codex internal command ID 48"
    );
    assert!(
        menu.contains("M15"),
        "menu spec must retain the color settings menu item"
    );
    assert!(
        menu.contains("最近のファイル"),
        "menu spec must retain recent files"
    );
    assert!(
        menu.contains("ピン留め"),
        "menu spec must retain pinned files"
    );
}
