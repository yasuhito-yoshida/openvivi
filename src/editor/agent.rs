mod errors;
mod events;
mod reflect;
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
    close_rect: Option<Rect>,
    messages: Vec<ChatMessage>,
    answer: Option<reflect::Answer>,
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    rx: Option<mpsc::Receiver<Event>>,
    next_id: u64,
    pending: HashMap<u64, PendingRequest>,
    thread_id: Option<String>,
    thread_cwd: Option<PathBuf>,
    current_turn_id: Option<String>,
    turn_state: TurnState,
    failed_prompt: Option<String>,
    approvals: Vec<ApprovalRequest>,
    confirm_disconnect: bool,
    confirm_unknown_turn: bool,
}

impl AgentPane {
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
}

mod protocol;
mod transport;
mod ui;

#[cfg(test)]
mod tests;
