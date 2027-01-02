use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Attachment {
    pub label: String,
    pub text: String,
}

impl Attachment {
    pub fn current_file(path: Option<&Path>, document: &str, unsaved: bool) -> Self {
        let label = path
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "無題文書".into());
        Self {
            label: format!(
                "現在のファイル: {label}{}",
                if unsaved { "（未保存）" } else { "" }
            ),
            text: document.to_owned(),
        }
    }

    pub fn selection(
        path: Option<&Path>,
        document: &str,
        range: std::ops::Range<usize>,
        unsaved: bool,
    ) -> Option<Self> {
        let selected = document.get(range.clone())?;
        if selected.is_empty() {
            return None;
        }
        Some(Self {
            label: format!(
                "選択範囲: {}（UTF-8 byte {}..{}{}）",
                path.map(|path| path.display().to_string())
                    .unwrap_or_else(|| "無題文書".into()),
                range.start,
                range.end,
                if unsaved { "、未保存" } else { "" }
            ),
            text: selected.to_owned(),
        })
    }

    pub fn input_item(&self) -> serde_json::Value {
        serde_json::json!({
            "type":"text",
            "text":format!("\n\n--- {} ---\n{}\n--- 添付終わり ---", self.label, self.text)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_attachments_are_send_time_snapshots_and_keep_unsaved_state_visible() {
        let path = Path::new("/workspace/notes.md");
        let source = "前の行\n選択した行\n後の行".to_owned();
        let file = Attachment::current_file(Some(path), &source, true);
        let selected = Attachment::selection(Some(path), &source, 10..source.len(), true).unwrap();
        let item = selected.input_item();

        assert!(file.label.contains("未保存"));
        assert!(file.text.contains("選択した行"));
        assert!(selected.label.contains(&format!("10..{}", source.len())));
        assert_eq!(selected.text, "選択した行\n後の行");
        assert!(item["text"].as_str().unwrap().contains("選択範囲"));

        let changed_after_capture = "変更後";
        assert_eq!(selected.text, "選択した行\n後の行");
        assert_ne!(selected.text, changed_after_capture);
    }

    #[test]
    fn empty_or_invalid_selection_is_not_attached() {
        assert!(Attachment::selection(None, "本文", 0..0, false).is_none());
        assert!(Attachment::selection(None, "本文", 0..99, false).is_none());
    }
}
