mod attachments;
mod changes;
mod errors;
mod events;
mod reflect;
mod session;
use eframe::egui::*;
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const INTERRUPT_TIMEOUT: Duration = Duration::from_secs(8);
const CHILD_GRACE: Duration = Duration::from_millis(700);

enum Event {
    Line(String),
    Failed(String),
    Exited,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum TurnState {
    #[default]
    Idle,
    Starting,
    Running,
    Approval,
    Interrupting,
    Unknown,
}

impl TurnState {
    fn label(self) -> &'static str {
        match self {
            Self::Idle => "接続済み",
            Self::Starting => "送信中",
            Self::Running => "応答中",
            Self::Approval => "承認待ち",
            Self::Interrupting => "停止要求中",
            Self::Unknown => "ターン結果未確定",
        }
    }
}

enum PendingKind {
    Initialize,
    StartThread,
    ResumeThread,
    ReadThread,
    ReadTurns,
    StartTurn { prompt: String },
    Interrupt { turn_id: String },
}

impl PendingKind {
    fn label(&self) -> &'static str {
        match self {
            Self::Initialize => "initialize（接続初期化）",
            Self::StartThread => "thread/start（新規会話開始）",
            Self::ResumeThread => "thread/resume（会話再開）",
            Self::ReadThread => "thread/read（会話状態取得）",
            Self::ReadTurns => "thread/turns/list（ターン状態取得）",
            Self::StartTurn { .. } => "turn/start（指示送信）",
            Self::Interrupt { .. } => "turn/interrupt（停止要求）",
        }
    }
}

struct PendingRequest {
    kind: PendingKind,
    started: Instant,
    timeout: Duration,
}

#[derive(Clone)]
struct ApprovalRequest {
    id: serde_json::Value,
    method: String,
    title: String,
    detail: String,
    decisions: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MessageRole {
    User,
    Assistant,
    Notice,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ChatMessage {
    role: MessageRole,
    text: String,
}

#[derive(Default)]
pub(super) struct AgentPane {
    pub(super) open: bool,
    connected: bool,
    status: String,
    pub(super) input: String,
    pub(super) input_focused: bool,
    ime: super::input::Composition,
    pending_ime_trigger: Option<(String, Instant)>,
    #[cfg(test)]
    pub(super) input_rect: Option<Rect>,
    #[cfg(test)]
    pub(super) send_rect: Option<Rect>,
    #[cfg(test)]
    pub(super) stop_rect: Option<Rect>,
    #[cfg(test)]
    close_rect: Option<Rect>,
    messages: Vec<ChatMessage>,
    answer: Option<reflect::Answer>,
    answer_history: Vec<reflect::Answer>,
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    rx: Option<mpsc::Receiver<Event>>,
    next_id: u64,
    pending: HashMap<u64, PendingRequest>,
    thread_id: Option<String>,
    thread_cwd: Option<PathBuf>,
    conversation_name: Option<String>,
    sessions: Option<session::Store>,
    sessions_loaded: bool,
    history_turns: Vec<serde_json::Value>,
    history_pages: usize,
    attach_current_file: bool,
    attach_selection: bool,
    changes: Vec<changes::Change>,
    apply_changes_requested: bool,
    current_turn_id: Option<String>,
    turn_state: TurnState,
    failed_prompt: Option<String>,
    approvals: Vec<ApprovalRequest>,
    confirm_disconnect: bool,
    confirm_unknown_turn: bool,
}

impl AgentPane {
    pub(super) fn has_pending_change_apply(&self) -> bool {
        self.apply_changes_requested
    }

    pub(super) fn selected_change_targets(&self) -> Vec<(PathBuf, String)> {
        let Some(root) = self.thread_cwd.as_deref() else {
            return Vec::new();
        };
        let mut targets = Vec::new();
        for change in self.changes.iter().filter(|change| change.selected) {
            if let Some(path) = changes::safe_path(root, &change.path)
                && !targets.iter().any(|(known, _)| known == &path)
            {
                targets.push((path, change.kind.clone()));
            }
        }
        targets
    }

    pub(super) fn apply_selected_changes(&mut self, ctx: &Context, tabs: &mut [super::Tab]) {
        if !self.apply_changes_requested {
            return;
        }
        self.apply_changes_requested = false;
        let selected = self
            .changes
            .iter()
            .enumerate()
            .filter(|(_, change)| change.selected)
            .map(|(index, change)| (index, change.clone()))
            .collect::<Vec<_>>();
        if selected.is_empty() {
            self.status = "適用する差分を選択してください".into();
            return;
        }
        let Some(root) = self.thread_cwd.as_deref() else {
            self.status = "作業フォルダーが特定できないため差分を適用しません".into();
            return;
        };
        let selected_count = selected.len();
        let mut drafts: HashMap<usize, String> = HashMap::new();
        let mut change_tabs = Vec::new();
        for (change_index, change) in &selected {
            if change.kind.eq_ignore_ascii_case("delete")
                || change.kind.eq_ignore_ascii_case("remove")
            {
                self.status = format!(
                    "{} は削除差分です。削除を保存する操作が未対応のため、差分全体を適用しません",
                    change.path.display()
                );
                return;
            }
            let Some(path) = changes::safe_path(root, &change.path) else {
                self.status = format!(
                    "{} が作業フォルダー外のため、差分全体を適用しません",
                    change.path.display()
                );
                return;
            };
            let Some(tab_index) = tabs.iter().position(|tab| {
                tab.doc
                    .path()
                    .is_some_and(|tab_path| session::canonical(tab_path) == path)
            }) else {
                self.status = format!(
                    "{} が開いていないため、差分全体を適用しません。対象文書を開いてください",
                    path.display()
                );
                return;
            };
            if !matches!(change.status.as_str(), "completed" | "complete") {
                self.status = format!(
                    "{} の差分が完了していないため、差分全体を適用しません",
                    change.path.display()
                );
                return;
            }
            let permission_path = if path.exists() {
                path.as_path()
            } else if let Some(parent) = path.parent() {
                parent
            } else {
                self.status = "差分対象の保存先を確認できません".into();
                return;
            };
            if std::fs::metadata(permission_path)
                .is_ok_and(|metadata| metadata.permissions().readonly())
            {
                self.status = format!(
                    "{} は読み取り専用のため、差分全体を適用しません",
                    change.path.display()
                );
                return;
            }
            if tabs[tab_index].locked() {
                self.status = format!(
                    "{} は読み取り専用または表モードのため、差分全体を適用しません",
                    path.display()
                );
                return;
            }
            match tabs[tab_index].doc.disk_matches_loaded_version() {
                Ok(true) => {}
                Ok(false) | Err(_) => {
                    self.status = format!(
                        "{} は読込後にディスク上で変更されたか確認できません。差分全体を適用しません",
                        path.display()
                    );
                    return;
                }
            }
            let base = drafts
                .get(&tab_index)
                .map(String::as_str)
                .unwrap_or(&tabs[tab_index].doc.text);
            match changes::apply_unified(base, &change.diff) {
                Ok(updated) => {
                    drafts.insert(tab_index, updated);
                    change_tabs.push(*change_index);
                }
                Err(reason) => {
                    self.status = format!(
                        "{} の差分が現在の本文と競合するため、差分全体を適用しません: {reason}",
                        path.display()
                    );
                    return;
                }
            }
        }
        for (tab_index, text) in drafts {
            let cursor = text.len();
            tabs[tab_index].change(ctx, text, cursor..cursor);
        }
        for index in change_tabs {
            self.changes[index].selected = false;
            self.changes[index].status = "OpenViViの編集バッファへ適用済み（未保存）".into();
        }
        self.status =
            format!("{selected_count}件の差分を編集バッファへ適用しました。保存は行っていません");
    }

    /// Shared presentation lifecycle for any provider hosted by this pane.
    pub(super) fn close_view(&mut self) {
        self.open = false;
        self.input_focused = false;
        self.ime = Default::default();
        self.pending_ime_trigger = None;
    }
    pub(super) fn toggle_view(&mut self) {
        if self.open {
            self.close_view();
        } else {
            self.open = true;
        }
    }
    fn add_message(&mut self, role: MessageRole, text: impl Into<String>) {
        self.messages.push(ChatMessage {
            role,
            text: text.into(),
        });
    }
    fn append_assistant_delta(&mut self, delta: &str) {
        if let Some(message) = self
            .messages
            .last_mut()
            .filter(|message| message.role == MessageRole::Assistant)
        {
            message.text.push_str(delta);
        } else {
            self.add_message(MessageRole::Assistant, delta);
        }
    }

    pub(super) fn remember_conversation(&mut self, id: &str, name: Option<&str>) {
        let Some(cwd) = self.thread_cwd.as_ref() else {
            return;
        };
        if let Some(name) = name.filter(|name| !name.trim().is_empty()) {
            self.conversation_name = Some(name.to_owned());
        }
        let conversation = session::Conversation {
            provider: "codex".into(),
            id: id.to_owned(),
            name: self
                .conversation_name
                .clone()
                .unwrap_or_else(|| format!("Codex会話 {}", &id[..id.len().min(12)])),
            cwd: session::canonical(cwd),
            updated_at: session::now(),
            active_turn: self.current_turn_id.clone(),
            turn_uncertain: self.turn_state != TurnState::Idle,
        };
        if let Some(store) = self.sessions.as_mut()
            && let Err(error) = store.upsert(conversation)
        {
            self.status = format!(
                "会話索引を保存できません。次回起動時に表示されない可能性があります: {error}"
            );
        }
    }

    fn collect_file_changes(&mut self, item: &serde_json::Value) {
        if item.get("type").and_then(|value| value.as_str()) != Some("fileChange") {
            return;
        }
        let Some(cwd) = self.thread_cwd.as_deref() else {
            return;
        };
        let status = item
            .get("status")
            .and_then(|value| value.as_str())
            .unwrap_or("inProgress")
            .to_owned();
        let item_id = item
            .get("id")
            .and_then(|value| value.as_str())
            .unwrap_or("file-change");
        let Some(items) = item.get("changes").and_then(|value| value.as_array()) else {
            return;
        };
        for value in items {
            let Some(mut change) = changes::Change::from_value(value, cwd, item_id) else {
                self.status =
                    "差分案にパス外または形式不正の変更が含まれるため、適用対象から除外しました"
                        .into();
                continue;
            };
            change.status = status.clone();
            if let Some(existing) = self
                .changes
                .iter_mut()
                .find(|existing| existing.item_id == change.item_id && existing.path == change.path)
            {
                existing.kind = change.kind;
                existing.diff = change.diff;
                existing.status = change.status;
            } else {
                self.changes.push(change);
            }
        }
    }

    fn load_sessions(&mut self) {
        if self.sessions_loaded {
            return;
        }
        self.sessions_loaded = true;
        match session::Store::system() {
            Ok(store) => self.sessions = Some(store),
            Err(error) => {
                self.status = format!("会話履歴を読み込めません: {error}");
                self.sessions = Some(session::Store::default());
            }
        }
    }
}

mod protocol;
mod transport;
mod ui;

#[cfg(test)]
mod tests;
