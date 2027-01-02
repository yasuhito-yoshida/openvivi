use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Conversation {
    pub provider: String,
    pub id: String,
    pub name: String,
    pub cwd: PathBuf,
    pub updated_at: u64,
    pub active_turn: Option<String>,
    pub turn_uncertain: bool,
}

#[derive(Default)]
pub(super) struct Store {
    pub conversations: Vec<Conversation>,
    path: Option<PathBuf>,
}

impl Store {
    pub fn system() -> io::Result<Self> {
        let base = if cfg!(windows) {
            std::env::var_os("APPDATA").map(PathBuf::from)
        } else {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| {
                    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config"))
                })
        }
        .ok_or_else(|| io::Error::other("設定ディレクトリが取得できません"))?;
        Self::load(base.join("OpenViVi/codex-conversations.json"))
    }

    pub fn load(path: PathBuf) -> io::Result<Self> {
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Self {
                    path: Some(path),
                    ..Default::default()
                });
            }
            Err(error) => return Err(error),
        };
        let value: serde_json::Value = serde_json::from_slice(&bytes)?;
        let Some(records) = value
            .get("conversations")
            .and_then(|value| value.as_array())
        else {
            return Err(io::Error::other("会話索引の形式が不正です"));
        };
        let mut conversations = Vec::new();
        for record in records {
            let (Some(provider), Some(id), Some(name), Some(cwd), Some(updated_at)) = (
                record.get("provider").and_then(|value| value.as_str()),
                record.get("id").and_then(|value| value.as_str()),
                record.get("name").and_then(|value| value.as_str()),
                record.get("cwd").and_then(|value| value.as_str()),
                record.get("updatedAt").and_then(|value| value.as_u64()),
            ) else {
                continue;
            };
            let entry = Conversation {
                provider: provider.to_owned(),
                id: id.to_owned(),
                name: name.to_owned(),
                cwd: PathBuf::from(cwd),
                updated_at,
                active_turn: record
                    .get("activeTurn")
                    .and_then(|value| value.as_str())
                    .map(str::to_owned),
                turn_uncertain: record
                    .get("turnUncertain")
                    .and_then(|value| value.as_bool())
                    .unwrap_or(false),
            };
            if !entry.provider.is_empty()
                && !entry.id.is_empty()
                && entry.cwd.is_absolute()
                && !conversations.iter().any(|known: &Conversation| {
                    known.provider == entry.provider && known.id == entry.id
                })
            {
                conversations.push(entry);
            }
        }
        conversations.sort_by_key(|entry| std::cmp::Reverse(entry.updated_at));
        conversations.truncate(100);
        Ok(Self {
            conversations,
            path: Some(path),
        })
    }

    pub fn upsert(&mut self, conversation: Conversation) -> io::Result<()> {
        if conversation.provider.is_empty()
            || conversation.id.is_empty()
            || !conversation.cwd.is_absolute()
        {
            return Err(io::Error::other("会話IDまたは作業フォルダーが不正です"));
        }
        self.conversations
            .retain(|known| known.provider != conversation.provider || known.id != conversation.id);
        self.conversations.insert(0, conversation);
        self.conversations.truncate(100);
        self.persist()
    }

    pub fn find(&self, provider: &str, id: &str) -> Option<&Conversation> {
        self.conversations
            .iter()
            .find(|entry| entry.provider == provider && entry.id == id)
    }

    fn persist(&self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::other("会話索引の保存先が不正です"))?;
        fs::create_dir_all(parent)?;
        let data = serde_json::to_vec_pretty(&serde_json::json!({
            "version": 1,
            "conversations": self.conversations.iter().map(|entry| serde_json::json!({
                "provider": entry.provider,
                "id": entry.id,
                "name": entry.name,
                "cwd": entry.cwd,
                "updatedAt": entry.updated_at,
                "activeTurn": entry.active_turn,
                "turnUncertain": entry.turn_uncertain
            })).collect::<Vec<_>>()
        }))?;
        let temp = parent.join(format!(".codex-conversations-{}.tmp", std::process::id()));
        fs::write(&temp, data)?;
        if let Err(error) = fs::rename(&temp, path) {
            let _ = fs::remove_file(temp);
            return Err(error);
        }
        Ok(())
    }
}

pub(super) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub(super) fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "openvivi-agent-sessions-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn conversation_metadata_survives_restart_without_message_or_secret_fields() {
        let root = root();
        let file = root.join("conversations.json");
        let mut store = Store::load(file.clone()).unwrap();
        store
            .upsert(Conversation {
                provider: "codex".into(),
                id: "thread-1".into(),
                name: "テスト会話".into(),
                cwd: root.clone(),
                updated_at: 123,
                active_turn: Some("turn-pending".into()),
                turn_uncertain: true,
            })
            .unwrap();

        let raw = fs::read_to_string(&file).unwrap();
        assert!(raw.contains("thread-1"));
        assert!(!raw.contains("指示本文"));
        assert!(!raw.contains("応答本文"));
        assert!(!raw.contains("token-secret"));
        let loaded = Store::load(file).unwrap();
        assert_eq!(loaded.conversations.len(), 1);
        assert_eq!(loaded.find("codex", "thread-1").unwrap().cwd, root);
        assert_eq!(
            loaded
                .find("codex", "thread-1")
                .unwrap()
                .active_turn
                .as_deref(),
            Some("turn-pending")
        );
        assert!(loaded.find("codex", "thread-1").unwrap().turn_uncertain);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn upsert_deduplicates_by_provider_and_thread_and_keeps_providers_separate() {
        let root = root();
        let file = root.join("conversations.json");
        let mut store = Store::load(file.clone()).unwrap();
        let record = |provider: &str, name: &str, time| Conversation {
            provider: provider.into(),
            id: "same-id".into(),
            name: name.into(),
            cwd: root.clone(),
            updated_at: time,
            active_turn: None,
            turn_uncertain: false,
        };
        store.upsert(record("codex", "古い表示", 1)).unwrap();
        store.upsert(record("claude", "別プロバイダー", 2)).unwrap();
        store.upsert(record("codex", "新しい表示", 3)).unwrap();
        let loaded = Store::load(file).unwrap();
        assert_eq!(loaded.conversations.len(), 2);
        assert_eq!(loaded.find("codex", "same-id").unwrap().name, "新しい表示");
        assert_eq!(
            loaded.find("claude", "same-id").unwrap().name,
            "別プロバイダー"
        );
        fs::remove_dir_all(root).unwrap();
    }
}
