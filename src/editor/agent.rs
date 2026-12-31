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

    fn render_messages(&self, ui: &mut Ui) {
        let content_width = ui.available_width();
        for message in &self.messages {
            ui.add_space(10.);
            match message.role {
                MessageRole::User => {
                    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                        let max_width = (content_width * 0.88).max(120.);
                        Frame::group(ui.style())
                            .inner_margin(Margin::symmetric(12, 9))
                            .show(ui, |ui| {
                                ui.set_max_width(max_width);
                                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                    ui.small("あなた");
                                    super::markdown::render_agent_markdown(ui, &message.text);
                                });
                            });
                    });
                }
                MessageRole::Assistant => {
                    ui.small("Codex");
                    if message.text.is_empty() && self.turn_state == TurnState::Running {
                        ui.weak("応答を待っています…");
                    } else {
                        super::markdown::render_agent_markdown(ui, &message.text);
                    }
                }
                MessageRole::Notice => {
                    ui.weak(&message.text);
                }
            }
            ui.add_space(8.);
        }
    }

    fn connect(&mut self, ctx: &Context, requested_cwd: &Path) {
        if self.connected {
            return;
        }
        let resuming = self.thread_id.is_some();
        if !resuming {
            self.thread_cwd = Some(normalize_cwd(requested_cwd));
        }
        let cwd = self
            .thread_cwd
            .clone()
            .unwrap_or_else(|| normalize_cwd(requested_cwd));
        let mut child = match codex_app_server_command()
            .current_dir(&cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => child,
            Err(e) => {
                self.status = diagnostic(
                    "接続／プロセス起動",
                    &format!("Codex App Serverを起動できません: {e}"),
                    "Codex CLIの導入と実行権限を確認し、接続を再試行してください",
                );
                self.turn_state = if self.current_turn_id.is_some() {
                    TurnState::Unknown
                } else {
                    TurnState::Idle
                };
                return;
            }
        };
        let Some(stdin) = child.stdin.take() else {
            self.status = diagnostic(
                "接続／標準入力",
                "子プロセスの入力を取得できません",
                "Codex CLIを確認して再接続してください",
            );
            terminate_child(child);
            return;
        };
        let Some(stdout) = child.stdout.take() else {
            self.status = diagnostic(
                "接続／標準出力",
                "子プロセスの応答ストリームを取得できません",
                "Codex CLIを確認して再接続してください",
            );
            drop(stdin);
            terminate_child(child);
            return;
        };
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                match line {
                    Ok(line) => {
                        if tx.send(Event::Line(line)).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Event::Failed(e.to_string()));
                        break;
                    }
                }
                repaint.request_repaint();
            }
            let _ = tx.send(Event::Exited);
            repaint.request_repaint();
        });
        self.child = Some(child);
        self.stdin = Some(stdin);
        self.rx = Some(rx);
        self.pending.clear();
        self.approvals.clear();
        self.connected = true;
        self.status = "接続／initialize: Codex App Serverの初期化応答を待っています".into();
        self.request(
            "initialize",
            serde_json::json!({
                "clientInfo": {
                    "name": "openvivi",
                    "title": "OpenViVi",
                    "version": env!("CARGO_PKG_VERSION")
                },
                "capabilities": { "experimentalApi": false }
            }),
            PendingKind::Initialize,
            REQUEST_TIMEOUT,
        );
    }

    fn request(
        &mut self,
        method: &str,
        params: serde_json::Value,
        kind: PendingKind,
        timeout: Duration,
    ) -> Option<u64> {
        self.next_id += 1;
        let id = self.next_id;
        let message = serde_json::json!({
            "jsonrpc": "2.0", "id": id, "method": method, "params": params
        });
        let sent = self
            .stdin
            .as_mut()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotConnected, "未接続"))
            .and_then(|stdin| writeln!(stdin, "{message}").and_then(|_| stdin.flush()));
        if let Err(e) = sent {
            self.status = diagnostic(
                "通信／要求送信",
                &format!("{method}を書き込めません: {e}"),
                "Codexとの接続を確認して再接続してください",
            );
            self.turn_state = TurnState::Unknown;
            self.close_transport();
            return None;
        }
        self.pending.insert(
            id,
            PendingRequest {
                kind,
                started: Instant::now(),
                timeout,
            },
        );
        Some(id)
    }

    fn notify(&mut self, method: &str, params: serde_json::Value) -> bool {
        let Some(stdin) = self.stdin.as_mut() else {
            return false;
        };
        let message = serde_json::json!({
            "jsonrpc": "2.0", "method": method, "params": params
        });
        if let Err(e) = writeln!(stdin, "{message}").and_then(|_| stdin.flush()) {
            self.status = diagnostic(
                "通信／通知送信",
                &format!("{method}を書き込めません: {e}"),
                "Codexとの接続を確認して再接続してください",
            );
            return false;
        }
        true
    }

    fn send_prompt(&mut self) {
        if !self.connected || self.thread_id.is_none() || self.turn_state != TurnState::Idle {
            return;
        }
        let prompt = self.input.trim().to_owned();
        if prompt.is_empty() {
            return;
        }
        let thread_id = self.thread_id.clone().unwrap_or_default();
        let Some(_) = self.request(
            "turn/start",
            serde_json::json!({
                "threadId": thread_id,
                "input": [{"type": "text", "text": prompt}]
            }),
            PendingKind::StartTurn {
                prompt: prompt.clone(),
            },
            REQUEST_TIMEOUT,
        ) else {
            return;
        };
        self.input.clear();
        self.turn_state = TurnState::Starting;
        self.status = "送信中".into();
    }

    fn interrupt(&mut self) {
        let (Some(thread_id), Some(turn_id)) =
            (self.thread_id.clone(), self.current_turn_id.clone())
        else {
            self.status = diagnostic(
                "ターン停止／turn/interrupt",
                "停止対象の会話IDまたはターンIDがありません",
                "ターン状態を確認し、実行中なら会話を再接続してください",
            );
            self.turn_state = TurnState::Unknown;
            return;
        };
        if self
            .request(
                "turn/interrupt",
                serde_json::json!({ "threadId": thread_id, "turnId": turn_id.clone() }),
                PendingKind::Interrupt { turn_id },
                INTERRUPT_TIMEOUT,
            )
            .is_some()
        {
            self.turn_state = TurnState::Interrupting;
            self.status = self.turn_state.label().into();
        }
    }

    fn handle_line(&mut self, line: &str) {
        let value: serde_json::Value = match serde_json::from_str(line) {
            Ok(value) => value,
            Err(_) => {
                self.protocol_error(
                    "通信／JSON受信",
                    "Codexから不正なJSON応答を受信しました。応答内容は解析できませんでした",
                );
                return;
            }
        };
        if let Some(method) = value.get("method").and_then(|v| v.as_str()) {
            if value.get("id").is_some() {
                self.handle_server_request(&value, method);
            } else {
                self.handle_notification(&value, method);
            }
            return;
        }
        let Some(id) = value.get("id").and_then(serde_json::Value::as_u64) else {
            self.protocol_error(
                "プロトコル／応答照合",
                "Codex応答に要求IDがなく、処理中の要求と対応づけられません",
            );
            return;
        };
        let Some(pending) = self.pending.remove(&id) else {
            self.protocol_error(
                "プロトコル／応答照合",
                &format!("要求ID {id} に一致する保留中の要求がありません"),
            );
            return;
        };
        if let Some(error) = value.get("error") {
            let message = error.get("message").and_then(|v| v.as_str()).unwrap_or(
                "Codex App Serverが要求を拒否しました。詳細メッセージは返されていません",
            );
            self.handle_request_error(pending.kind, message);
            return;
        }
        let Some(result) = value.get("result") else {
            self.protocol_error(
                "プロトコル／応答解析",
                &format!(
                    "{}への応答にresultとerrorのどちらもありません",
                    pending.kind.label()
                ),
            );
            return;
        };
        match pending.kind {
            PendingKind::Initialize => {
                if !self.notify("initialized", serde_json::json!({})) {
                    self.close_transport();
                    return;
                }
                if let Some(thread_id) = self.thread_id.clone() {
                    self.status = "既存の会話を再開中".into();
                    self.request(
                        "thread/resume",
                        serde_json::json!({
                            "threadId": thread_id,
                            "cwd": self.thread_cwd.as_ref().map(|p| p.display().to_string())
                        }),
                        PendingKind::ResumeThread,
                        REQUEST_TIMEOUT,
                    );
                } else {
                    self.start_thread();
                }
            }
            PendingKind::StartThread => {
                let thread_id = result
                    .pointer("/thread/id")
                    .and_then(|v| v.as_str())
                    .or_else(|| result.pointer("/threadId").and_then(|v| v.as_str()));
                if let Some(thread_id) = thread_id {
                    self.thread_id = Some(thread_id.to_owned());
                    self.status = if self.turn_state == TurnState::Unknown {
                        "会話を再開しました。直前のターン結果を確認してください".into()
                    } else {
                        "接続済み".into()
                    };
                    if self.turn_state != TurnState::Unknown {
                        self.turn_state = TurnState::Idle;
                    }
                } else {
                    self.protocol_error(
                        "会話開始／thread/start",
                        "成功応答に会話IDがありません。会話を開始できません",
                    );
                }
            }
            PendingKind::ResumeThread => {
                let thread_id = result
                    .pointer("/thread/id")
                    .and_then(|v| v.as_str())
                    .or_else(|| result.pointer("/threadId").and_then(|v| v.as_str()));
                if let Some(thread_id) = thread_id {
                    self.thread_id = Some(thread_id.to_owned());
                    self.status = "再接続後のターン状態を確認中".into();
                    self.request(
                        "thread/read",
                        serde_json::json!({"threadId": thread_id}),
                        PendingKind::ReadThread,
                        REQUEST_TIMEOUT,
                    );
                } else {
                    self.protocol_error(
                        "会話再開／thread/resume",
                        "成功応答に会話IDがありません。既存会話を再開できません",
                    );
                }
            }
            PendingKind::ReadThread => {
                let thread_id = self.thread_id.clone().unwrap_or_default();
                self.request(
                    "thread/turns/list",
                    serde_json::json!({
                        "threadId": thread_id,
                        "limit": 10,
                        "sortDirection": "desc",
                        "itemsView": "summary"
                    }),
                    PendingKind::ReadTurns,
                    REQUEST_TIMEOUT,
                );
            }
            PendingKind::ReadTurns => {
                let turns = result.get("data").and_then(|v| v.as_array());
                let matched = turns.and_then(|turns| {
                    turns.iter().find(|turn| {
                        turn.get("id").and_then(|v| v.as_str()) == self.current_turn_id.as_deref()
                    })
                });
                if let Some(turn) = matched {
                    let turn_status = turn
                        .get("status")
                        .and_then(|v| v.as_str())
                        .or_else(|| turn.pointer("/status/type").and_then(|v| v.as_str()))
                        .unwrap_or("");
                    match turn_status {
                        "completed" | "complete" => {
                            self.turn_state = TurnState::Idle;
                            self.current_turn_id = None;
                            self.status = "再接続後にターン完了を確認しました".into();
                        }
                        "interrupted" => {
                            self.turn_state = TurnState::Idle;
                            self.current_turn_id = None;
                            self.status = "再接続後にターン中断を確認しました".into();
                        }
                        "failed" => {
                            let turn_id = turn.get("id").and_then(|value| value.as_str());
                            let failure = format_turn_error(turn.get("error"), turn_id);
                            self.turn_state = TurnState::Idle;
                            self.current_turn_id = None;
                            self.status = failure;
                        }
                        "inProgress" | "running" | "active" => {
                            self.turn_state = TurnState::Running;
                            self.status = "再接続した会話でターン実行中".into();
                        }
                        _ => {
                            self.turn_state = TurnState::Unknown;
                            self.status = diagnostic(
                                "会話状態照会／thread/turns/list",
                                "対象ターンの状態が既知の完了・中断・失敗・実行中のいずれにも該当しません",
                                "結果未確定として扱います。状態を再確認し、指示を自動再送しません",
                            );
                        }
                    }
                } else if self.current_turn_id.is_some() {
                    self.turn_state = TurnState::Unknown;
                    self.status = diagnostic(
                        "会話状態照会／thread/turns/list",
                        "再開した会話に対象ターンが見つかりません",
                        "結果未確定として扱います。会話履歴を確認し、指示を自動再送しません",
                    );
                } else if self.turn_state == TurnState::Idle {
                    self.status = "接続済み".into();
                }
            }
            PendingKind::StartTurn { prompt } => {
                let turn_id = result
                    .pointer("/turn/id")
                    .and_then(|v| v.as_str())
                    .or_else(|| result.get("turnId").and_then(|v| v.as_str()));
                if let Some(turn_id) = turn_id {
                    self.answer = None;
                    self.current_turn_id = Some(turn_id.to_owned());
                    self.add_message(MessageRole::User, prompt);
                    self.add_message(MessageRole::Assistant, String::new());
                    self.turn_state = TurnState::Running;
                    self.status = self.turn_state.label().into();
                } else {
                    self.add_message(MessageRole::User, prompt);
                    self.add_message(
                        MessageRole::Notice,
                        "ターン結果未確定。会話状態を確認してください。",
                    );
                    self.protocol_error("ターン送信／turn/start", "成功応答にターンIDがありません。送信結果は未確定のため自動再送しません。会話状態を確認してください");
                }
            }
            PendingKind::Interrupt { turn_id } => {
                if self.current_turn_id.as_deref() == Some(&turn_id) {
                    self.status = format!(
                        "ターン停止／turn/interrupt: ターンID {turn_id}への停止要求をApp Serverが受理しました。次の操作: 中断完了または失敗通知を待ってください。"
                    );
                    self.turn_state = TurnState::Interrupting;
                }
            }
        }
    }

    fn handle_request_error(&mut self, kind: PendingKind, message: &str) {
        let action = match &kind {
            PendingKind::Initialize | PendingKind::StartThread | PendingKind::ResumeThread => {
                "Codex CLIの認証・接続状態を確認して再接続してください"
            }
            PendingKind::ReadThread | PendingKind::ReadTurns => {
                "会話を再接続して状態を再確認してください。ターンは自動再送しません"
            }
            PendingKind::StartTurn { .. } => {
                "指示は保持されています。原因を解消してから利用者が再送してください"
            }
            PendingKind::Interrupt { .. } => "停止できたか確認するため会話状態を再取得してください",
        };
        self.status = diagnostic(
            &format!("Codex App Server／{}", kind.label()),
            message,
            action,
        );
        match kind {
            PendingKind::StartTurn { prompt } => {
                self.failed_prompt = Some(prompt);
                self.turn_state = TurnState::Idle;
            }
            PendingKind::Interrupt { .. } => self.turn_state = TurnState::Unknown,
            PendingKind::Initialize | PendingKind::StartThread | PendingKind::ResumeThread => {
                if self.current_turn_id.is_some() {
                    self.turn_state = TurnState::Unknown;
                }
                self.close_transport();
            }
            PendingKind::ReadThread | PendingKind::ReadTurns => {
                self.turn_state = TurnState::Unknown;
                self.status = diagnostic(
                    "会話状態照会／thread/read・thread/turns/list",
                    message,
                    "ターン結果は未確定です。会話を再接続して再確認してください",
                );
            }
        }
    }

    fn handle_notification(&mut self, value: &serde_json::Value, method: &str) {
        match method {
            "thread/started" => {
                if let Some(id) = value.pointer("/params/thread/id").and_then(|v| v.as_str()) {
                    self.thread_id = Some(id.to_owned());
                }
            }
            "turn/started" => {
                if let Some(turn) = value.pointer("/params/turn") {
                    if let Some(id) = turn.get("id").and_then(|v| v.as_str()) {
                        self.current_turn_id = Some(id.to_owned());
                    }
                    self.turn_state = TurnState::Running;
                    self.status = self.turn_state.label().into();
                }
            }
            "item/agentMessage/delta" | "item/completed" => {
                self.track_answer(value, method);
                if method == "item/completed" {
                    return;
                }
                if let Some(delta) = value.pointer("/params/delta").and_then(|v| v.as_str()) {
                    self.append_assistant_delta(delta);
                }
            }
            "turn/completed" => {
                let turn = value.pointer("/params/turn");
                let id = turn.and_then(|v| v.get("id")).and_then(|v| v.as_str());
                if id.is_some() && id != self.current_turn_id.as_deref() {
                    return;
                }
                let terminal = turn
                    .and_then(|v| v.get("status"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("completed");
                let turn_error = turn.and_then(|v| v.get("error"));
                if let Some(answer) = &mut self.answer {
                    answer.completed = matches!(terminal, "completed" | "complete")
                        && id == Some(answer.turn.as_str())
                        && turn_error.is_none_or(|err| err.is_null())
                        && value
                            .pointer("/params/threadId")
                            .and_then(|v| v.as_str())
                            .is_none_or(|thread| thread == answer.thread);
                }
                self.turn_state = TurnState::Idle;
                self.current_turn_id = None;
                self.status = match terminal {
                    "interrupted" => "ターンを中断しました".into(),
                    "failed" => {
                        format_turn_error(turn_error, id.or(self.current_turn_id.as_deref()))
                    }
                    _ => "接続済み".into(),
                };
            }
            "serverRequest/resolved" => {
                if let Some(id) = value.pointer("/params/requestId") {
                    self.approvals.retain(|approval| &approval.id != id);
                }
            }
            "error" => {
                self.status = format_app_server_error(value.get("params"));
            }
            _ => {}
        }
    }

    fn handle_server_request(&mut self, value: &serde_json::Value, method: &str) {
        let Some(id) = value.get("id").cloned() else {
            self.protocol_error(
                "承認／サーバー要求",
                "承認要求にJSON-RPC IDがありません。安全のため要求を許可していません",
            );
            return;
        };
        if method != "item/commandExecution/requestApproval"
            && method != "item/fileChange/requestApproval"
        {
            self.send_server_error(&id, -32601, "OpenViViはこのサーバー要求に未対応です");
            self.status = diagnostic(
                "プロトコル／サーバー要求",
                &format!("未対応の要求 {method} を受信し、拒否しました"),
                "Codex CLIとOpenViViの対応バージョンを確認して再接続してください",
            );
            return;
        }
        let params = value.get("params").cloned().unwrap_or_default();
        let is_command = method == "item/commandExecution/requestApproval";
        let title = if is_command {
            "Codexがコマンド実行の承認を求めています".to_owned()
        } else {
            "Codexがファイル変更の承認を求めています".to_owned()
        };
        let mut details = Vec::new();
        for key in [
            "reason",
            "command",
            "cwd",
            "grantRoot",
            "threadId",
            "turnId",
        ] {
            if let Some(text) = params.get(key).and_then(|v| v.as_str()) {
                details.push(format!("{key}: {text}"));
            }
        }
        let decisions = match params.get("availableDecisions").and_then(|v| v.as_array()) {
            Some(items) => items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .filter(|item| matches!(item.as_str(), "accept" | "decline" | "cancel"))
                .collect(),
            None => vec!["accept".into(), "decline".into(), "cancel".into()],
        };
        self.approvals.push(ApprovalRequest {
            id,
            method: method.into(),
            title,
            detail: details.join("\n"),
            decisions,
        });
        self.turn_state = TurnState::Approval;
        self.status = self.turn_state.label().into();
    }

    fn respond_approval(&mut self, id: &serde_json::Value, decision: &str) {
        let Some(approval) = self.approvals.iter().find(|item| &item.id == id) else {
            return;
        };
        if !approval.decisions.iter().any(|item| item == decision) {
            self.status = diagnostic(
                "承認応答／選択検証",
                &format!("選択 {decision} はCodexが提示した選択肢にありません"),
                "表示中の許可・拒否・キャンセルから選び直してください",
            );
            return;
        }
        let response = serde_json::json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": { "decision": decision }
        });
        let Some(stdin) = self.stdin.as_mut() else {
            self.status = diagnostic(
                "承認応答／送信",
                "Codex App Serverとの接続が切れているため応答できません",
                "要求を許可済みとは扱いません。会話を再接続して状態を確認してください",
            );
            return;
        };
        if let Err(e) = writeln!(stdin, "{response}").and_then(|_| stdin.flush()) {
            self.status = diagnostic(
                "承認応答／送信",
                &format!("Codex App Serverへ応答を書き込めません: {e}"),
                "要求を許可済みとは扱いません。接続を確認して再接続してください",
            );
            return;
        }
        self.approvals.retain(|item| &item.id != id);
        self.status = "承認応答を送信しました".into();
        if self.approvals.is_empty() && self.turn_state == TurnState::Approval {
            self.turn_state = TurnState::Running;
        }
    }

    fn send_server_error(&mut self, id: &serde_json::Value, code: i32, message: &str) {
        if let Some(stdin) = self.stdin.as_mut() {
            let response = serde_json::json!({
                "jsonrpc": "2.0", "id": id,
                "error": { "code": code, "message": message }
            });
            let _ = writeln!(stdin, "{response}").and_then(|_| stdin.flush());
        }
    }

    fn protocol_error(&mut self, phase: &str, cause: &str) {
        self.status = diagnostic(
            phase,
            cause,
            "会話を再接続して状態を確認してください。送信済み指示は自動再送しません",
        );
        if self.turn_state != TurnState::Idle || self.current_turn_id.is_some() {
            self.turn_state = TurnState::Unknown;
        }
        self.preserve_inflight_prompt();
        self.close_transport();
    }

    fn preserve_inflight_prompt(&mut self) {
        if let Some(prompt) = self
            .pending
            .values()
            .find_map(|request| match &request.kind {
                PendingKind::StartTurn { prompt } => Some(prompt.clone()),
                _ => None,
            })
        {
            self.add_message(MessageRole::User, prompt);
            self.add_message(
                MessageRole::Notice,
                "送信結果未確定。会話状態を確認してください。",
            );
            self.turn_state = TurnState::Unknown;
        }
    }

    fn start_thread(&mut self) {
        let cwd = self
            .thread_cwd
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| ".".into());
        self.request(
            "thread/start",
            serde_json::json!({
                "cwd": cwd,
                "approvalPolicy": "on-request",
                "sandbox": "workspace-write"
            }),
            PendingKind::StartThread,
            REQUEST_TIMEOUT,
        );
    }

    fn disconnect(&mut self, ctx: &Context) {
        self.preserve_inflight_prompt();
        if self.turn_state == TurnState::Starting
            || self.turn_state == TurnState::Running
            || self.turn_state == TurnState::Approval
            || self.turn_state == TurnState::Interrupting
        {
            self.turn_state = TurnState::Unknown;
            self.status = "切断／利用者操作: 実行中のターンを中断せず接続を閉じました。ターン結果は未確定です。次の操作: 再接続して同じ会話のターン状態を確認してください。".into();
        } else {
            self.status = "未接続".into();
        }
        self.connected = false;
        self.pending.clear();
        self.approvals.clear();
        self.stdin.take();
        if let Some(child) = self.child.take() {
            terminate_child_gracefully(child, CHILD_GRACE);
        }
        self.rx.take();
        self.confirm_disconnect = false;
        ctx.request_repaint();
    }

    pub(super) fn show(&mut self, ctx: &Context, tab: &mut super::Tab) {
        let events = self
            .rx
            .as_ref()
            .map(|rx| rx.try_iter().collect::<Vec<_>>())
            .unwrap_or_default();
        for event in events {
            match event {
                Event::Line(line) => self.handle_line(&line),
                Event::Failed(error) => self.protocol_error(
                    "通信／標準出力読取",
                    &format!("Codex App Serverからの応答を読み取れません: {error}"),
                ),
                Event::Exited => {
                    self.preserve_inflight_prompt();
                    self.connected = false;
                    self.pending.clear();
                    self.approvals.clear();
                    if self.turn_state != TurnState::Idle || self.current_turn_id.is_some() {
                        self.turn_state = TurnState::Unknown;
                        self.status = "接続／Codex App Server終了: 実行中ターンの完了通知前にプロセスが終了しました。ターン結果は未確定です。次の操作: 再接続して同じ会話の状態を確認してください。".into();
                    } else {
                        self.status = "接続／Codex App Server終了: プロセスが終了しました。次の操作: Codex CLIの状態を確認して再接続してください。".into();
                    }
                    if let Some(mut child) = self.child.take() {
                        if child.try_wait().ok().flatten().is_none() {
                            let _ = child.kill();
                        }
                        let _ = child.wait();
                    }
                    self.stdin.take();
                }
            }
        }
        self.expire_requests();
        if !self.pending.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if !self.open {
            self.input_focused = false;
            self.ime = Default::default();
            self.pending_ime_trigger = None;
            return;
        }
        let requested_cwd = tab
            .doc
            .path()
            .and_then(Path::parent)
            .unwrap_or_else(|| Path::new("."));
        let mut send_now = false;
        let mut restore_failed_prompt = false;
        let mut accept_unknown_turn = false;
        let mut approval_action: Option<(serde_json::Value, String)> = None;
        SidePanel::right("codex-agent-pane")
            .default_width(420.)
            .width_range(300.0..=600.0)
            .resizable(true)
            .show_animated(ctx, ctx.screen_rect().width() >= 800., |ui| {
                ui.horizontal(|ui| {
                    ui.heading("Codex");
                    if ui
                        .button(if self.connected {
                            "切断"
                        } else {
                            "接続／再接続"
                        })
                        .clicked()
                    {
                        if self.connected {
                            let active = self.turn_state != TurnState::Idle;
                            self.confirm_disconnect = active;
                            if !active {
                                self.disconnect(ctx);
                            }
                        } else {
                            self.connect(ctx, requested_cwd);
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let close = ui.button("閉じる");
                        #[cfg(test)]
                        {
                            self.close_rect = Some(close.rect);
                        }
                        if close.clicked() {
                            self.close_view();
                        }
                    });
                });
                ui.add(Label::new(&self.status).wrap());
                let shown_cwd = self.thread_cwd.as_deref().unwrap_or(requested_cwd);
                ui.label(format!("会話の作業フォルダー: {}", shown_cwd.display()));
                if wslg_needs_ime_setup() {
                    ui.colored_label(
                        Color32::from_rgb(150, 85, 0),
                        "WSLgではUbuntu側のIME（Mozcなど）が必要です",
                    );
                }
                ui.separator();
                for approval in &self.approvals {
                    ui.group(|ui| {
                        ui.strong(&approval.title);
                        ui.small(&approval.method);
                        if !approval.detail.is_empty() {
                            ui.label(&approval.detail);
                        }
                        if approval.decisions.is_empty() {
                            ui.label("この承認要求の選択肢に未対応です。接続を維持しても要求には回答しません。");
                        }
                        ui.horizontal_wrapped(|ui| {
                            for (decision, label) in [
                                ("accept", "許可"),
                                ("decline", "拒否"),
                                ("cancel", "キャンセル"),
                            ] {
                                if approval.decisions.iter().any(|item| item == decision)
                                    && ui.button(label).clicked()
                                {
                                    approval_action = Some((approval.id.clone(), decision.into()));
                                }
                            }
                        });
                    });
                }
                let available = ui.available_rect_before_wrap();
                let line_height = ui.text_style_height(&TextStyle::Body);
                let footer_height = (line_height * 4. + ui.spacing().item_spacing.y * 3. + 70.)
                    .min(available.height() * 0.65);
                let footer_rect = Rect::from_min_max(
                    pos2(available.left(), available.bottom() - footer_height),
                    available.max,
                );
                let conversation_height = (footer_rect.top() - ui.cursor().top()).max(0.);
                ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .max_height(conversation_height)
                    .min_scrolled_height(conversation_height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.render_messages(ui));
                ui.scope_builder(UiBuilder::new().max_rect(footer_rect), |ui| {
                    let input_id = Id::new("codex-instruction");
                    if self.input_focused {
                        super::ime_trace::log(ctx, format_args!("chat.request_focus"));
                        ui.memory_mut(|memory| memory.request_focus(input_id));
                    }
                    if self.input_focused {
                        ui.input_mut(|input| {
                            let ime_begins_in_frame = input.events.iter().any(|event| {
                                matches!(event, eframe::egui::Event::Ime(ImeEvent::Enabled))
                                    || matches!(event, eframe::egui::Event::Ime(ImeEvent::Preedit(text)) if !text.is_empty())
                            });
                            if ime_begins_in_frame
                                && let Some((trigger, started)) = self.pending_ime_trigger.take()
                                && started.elapsed() <= Duration::from_secs(1)
                                && self.input.ends_with(&trigger)
                                && input.events.iter().any(|e| matches!(e, eframe::egui::Event::Text(s) if s == &trigger))
                            {
                                self.input.truncate(self.input.len() - trigger.len());
                            }
                            let plain_text_event = input.events.iter().rev().find_map(|event| {
                                if let eframe::egui::Event::Text(text) = event {
                                    let mut chars = text.chars();
                                    let is_ascii_letter = chars
                                        .next()
                                        .is_some_and(|ch| ch.is_ascii_alphabetic())
                                        && chars.next().is_none();
                                    is_ascii_letter.then(|| text.clone())
                                } else {
                                    None
                                }
                            });
                            if self.ime.filter(&mut input.events) {
                                input.events.retain(|e| !matches!(e, eframe::egui::Event::Text(_)));
                                self.pending_ime_trigger = None;
                            } else if let Some(text) = plain_text_event {
                                self.pending_ime_trigger = Some((text, Instant::now()));
                            }
                        });
                    } else {
                        self.ime = Default::default();
                        self.pending_ime_trigger = None;
                    }
                    let input_response = ui.add(
                        TextEdit::multiline(&mut self.input)
                            .desired_rows(4)
                            .hint_text("Codexへの指示")
                            .id(input_id),
                    );
                    super::ime_trace::log(ctx, format_args!("chat gained={} lost={} changed={}",input_response.gained_focus(),input_response.lost_focus(),input_response.changed()));
                    #[cfg(test)]
                    {
                        self.input_rect = Some(input_response.rect);
                    }
                    if input_response.clicked() {
                        ui.memory_mut(|memory| memory.request_focus(input_response.id));
                    }
                    let clicked_outside = ui.input(|i| {
                        i.pointer.primary_clicked()
                            && i.pointer
                                .interact_pos()
                                .is_some_and(|pos| !input_response.rect.contains(pos))
                    });
                    if clicked_outside {
                        input_response.surrender_focus();
                    }
                    self.input_focused = input_response.has_focus()
                        || input_response.clicked()
                        || self.input_focused && !clicked_outside;
                    if self.input_focused {
                        input_response.request_focus();
                    }
                    // The focused TextEdit supplies the window IME state and caret
                    // rectangle via PlatformOutput, including on return to the body.
                    if self.input_focused
                        && ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Enter))
                    {
                        send_now = true;
                    }
                    if self.input_focused
                        && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
                    {
                        input_response.surrender_focus();
                        self.input_focused = false;
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                self.connected
                                    && self.thread_id.is_some()
                                    && matches!(self.turn_state, TurnState::Idle | TurnState::Unknown),
                                Button::new(self.local_action_label().unwrap_or("送信")),
                            )
                            .clicked()
                        {
                            if self.turn_state == TurnState::Unknown {
                                self.confirm_unknown_turn = true;
                            } else {
                                send_now = true;
                            }
                        }
                        if ui
                            .add_enabled(
                                matches!(self.turn_state, TurnState::Running | TurnState::Approval),
                                Button::new("停止"),
                            )
                            .clicked()
                        {
                            self.interrupt();
                        }
                        if self.failed_prompt.is_some() && ui.button("失敗した指示を戻す").clicked()
                        {
                            restore_failed_prompt = true;
                        }
                    });
                });
            });
        if let Some((id, decision)) = approval_action {
            self.respond_approval(&id, &decision);
        }
        if restore_failed_prompt {
            if self.input.trim().is_empty() {
                self.input = self.failed_prompt.take().unwrap_or_default();
                self.input_focused = true;
            } else {
                self.status = "ターン送信／指示復元: 入力欄に既存の指示があるため、失敗した指示は別に保持中です。次の操作: 既存入力を送信または退避してから「失敗した指示を戻す」を選んでください。".into();
            }
        }
        if send_now && self.turn_state == TurnState::Unknown {
            self.confirm_unknown_turn = true;
            send_now = false;
        }
        if self.confirm_disconnect {
            Window::new("Codexを切断")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("ターンの結果が未確定になる可能性があります。切断しますか？");
                    ui.horizontal(|ui| {
                        if ui.button("切断").clicked() {
                            self.disconnect(ctx);
                        }
                        if ui.button("キャンセル").clicked() {
                            self.confirm_disconnect = false;
                        }
                    });
                });
        }
        if self.confirm_unknown_turn {
            Window::new("ターン結果を確認できません")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("前の指示が実行中の可能性があります。新しい指示を送ると作業が重複する場合があります。");
                    ui.horizontal(|ui| {
                        if ui.button("新しい指示を送信").clicked() {
                            accept_unknown_turn = true;
                            self.confirm_unknown_turn = false;
                        }
                        if ui.button("戻る").clicked() {
                            self.confirm_unknown_turn = false;
                        }
                    });
                });
        }
        if accept_unknown_turn {
            self.turn_state = TurnState::Idle;
            self.current_turn_id = None;
            send_now = true;
        }
        if send_now && !self.reflect_prompt(ctx, tab) {
            self.send_prompt();
        }
    }

    fn expire_requests(&mut self) {
        let now = Instant::now();
        let expired = self
            .pending
            .iter()
            .filter_map(|(id, request)| {
                (now.duration_since(request.started) >= request.timeout).then_some(*id)
            })
            .collect::<Vec<_>>();
        for id in expired {
            if let Some(request) = self.pending.remove(&id) {
                match request.kind {
                    PendingKind::StartTurn { prompt } => {
                        self.add_message(MessageRole::User, prompt);
                        self.add_message(
                            MessageRole::Notice,
                            "送信結果未確定。会話状態を確認してください。",
                        );
                        self.turn_state = TurnState::Unknown;
                        self.status = diagnostic(
                            "ターン送信／turn/start タイムアウト",
                            "20秒以内に成功・拒否応答がありません。サーバーで開始済みの可能性があります",
                            "結果未確定として会話状態を確認してください。重複防止のため自動再送しません",
                        );
                    }
                    PendingKind::Interrupt { .. } => {
                        self.turn_state = TurnState::Unknown;
                        self.status = diagnostic(
                            "ターン停止／turn/interrupt タイムアウト",
                            "8秒以内に停止要求への応答がありません",
                            "ターン結果は未確定です。会話状態を再取得してください",
                        );
                    }
                    PendingKind::Initialize
                    | PendingKind::StartThread
                    | PendingKind::ResumeThread => {
                        self.connected = false;
                        self.turn_state = if self.current_turn_id.is_some() {
                            TurnState::Unknown
                        } else {
                            TurnState::Idle
                        };
                        self.status = diagnostic(
                            &format!("接続・会話準備／{} タイムアウト", request.kind.label()),
                            "20秒以内にApp Serverから応答がありません",
                            "Codex CLIの起動・認証状態を確認して再接続してください",
                        );
                        self.close_transport();
                    }
                    PendingKind::ReadThread | PendingKind::ReadTurns => {
                        self.turn_state = TurnState::Unknown;
                        self.status = diagnostic(
                            &format!("会話状態照会／{} タイムアウト", request.kind.label()),
                            "20秒以内にApp Serverから状態応答がありません",
                            "ターン結果は未確定です。接続を確認して会話状態を再照会してください",
                        );
                    }
                }
            }
        }
    }

    fn close_transport(&mut self) {
        self.stdin.take();
        self.pending.clear();
        self.approvals.clear();
        if let Some(child) = self.child.take() {
            terminate_child_gracefully(child, CHILD_GRACE);
        }
        self.rx.take();
        self.connected = false;
    }
}

fn diagnostic(phase: &str, cause: &str, next: &str) -> String {
    format!("{phase}で失敗: {cause}。次の操作: {next}。")
}

fn format_app_server_error(params: Option<&serde_json::Value>) -> String {
    let error = params.and_then(|params| params.get("error"));
    let message = error
        .and_then(|error| error.get("message"))
        .and_then(|value| value.as_str())
        .filter(|message| !message.trim().is_empty())
        .unwrap_or("App Serverが実行エラーを通知しましたが、詳細メッセージはありません");
    let category = error
        .and_then(|error| error.get("codexErrorInfo"))
        .and_then(|value| value.as_str())
        .filter(|category| !category.is_empty());
    let details = error
        .and_then(|error| error.get("additionalDetails"))
        .and_then(|value| value.as_str())
        .filter(|details| !details.trim().is_empty());
    let retrying = params
        .and_then(|params| params.get("willRetry"))
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    let cause = format_error_parts(message, category, details);
    if retrying {
        diagnostic(
            "ターン実行／App Server error通知",
            &cause,
            "サーバーが再試行中です。完了または失敗通知を待ってください",
        )
    } else {
        diagnostic(
            "ターン実行／App Server error通知",
            &cause,
            "会話状態を確認してください。必要なら原因を解消して利用者が再送してください",
        )
    }
}

fn format_turn_error(error: Option<&serde_json::Value>, turn_id: Option<&str>) -> String {
    let Some(error) = error else {
        let cause = "App Serverのturn/completedがfailedを返しましたが、turn.error詳細はありません";
        return diagnostic(
            "ターン実行／turn/completed",
            cause,
            "Codex CLIの認証・利用状況・通信状態を確認し、必要なら利用者が再送してください",
        );
    };
    let raw_message = error
        .get("message")
        .and_then(|value| value.as_str())
        .filter(|message| !message.trim().is_empty())
        .unwrap_or("App Serverからエラーメッセージは返されていません");
    let (message, nested_code, nested_subreason) = normalize_error_message(raw_message);
    let category = error_category(error).or(nested_code);
    let details = error
        .get("additionalDetails")
        .and_then(|value| value.as_str())
        .filter(|details| !details.trim().is_empty());
    let detail_text = match (details, nested_subreason.as_deref()) {
        (Some(details), Some(subreason)) => Some(format!("{details}; {subreason}")),
        (Some(details), None) => Some(details.to_owned()),
        (None, Some(subreason)) => Some(subreason.to_owned()),
        (None, None) => None,
    };
    let cause = format_error_parts(&message, category.as_deref(), detail_text.as_deref());
    let turn = turn_id
        .map(|id| format!("ターンID {id}: "))
        .unwrap_or_default();
    diagnostic(
        "ターン実行／turn/completed",
        &format!("{turn}{cause}"),
        turn_error_action(category.as_deref()),
    )
}

fn normalize_error_message(raw: &str) -> (String, Option<String>, Option<String>) {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return (raw.to_owned(), None, None);
    };
    let nested = value
        .get("error")
        .filter(|error| error.is_object())
        .unwrap_or(&value);
    let message = nested
        .get("message")
        .and_then(|value| value.as_str())
        .unwrap_or(raw)
        .to_owned();
    let code = nested
        .get("code")
        .and_then(|value| value.as_str())
        .map(str::to_owned);
    let subreason = nested
        .get("subreason")
        .and_then(|value| value.as_str())
        .map(str::to_owned);
    (message, code, subreason)
}

fn error_category(error: &serde_json::Value) -> Option<String> {
    let category = error.get("codexErrorInfo")?;
    if let Some(category) = category.as_str().filter(|category| !category.is_empty()) {
        return Some(category.to_owned());
    }
    let categories = category.as_object()?;
    let (name, detail) = categories.iter().next()?;
    let code = detail
        .get("code")
        .and_then(|value| value.as_str())
        .or_else(|| {
            detail
                .pointer("/error/code")
                .and_then(|value| value.as_str())
        });
    Some(
        code.filter(|code| !code.is_empty())
            .unwrap_or(name)
            .to_owned(),
    )
}

fn format_error_parts(message: &str, category: Option<&str>, details: Option<&str>) -> String {
    let mut result = String::new();
    if let Some(category) = category {
        result.push_str(&format!("分類 {category}: "));
    }
    result.push_str(message);
    if let Some(details) = details {
        result.push_str(&format!("。追加情報: {details}"));
    }
    result
}

fn turn_error_action(category: Option<&str>) -> &'static str {
    match category.unwrap_or("") {
        "model_not_found" | "model_not_in_accessible_catalog" => {
            "Codex CLIのモデル設定を、ChatGPTアカウントで利用可能なモデルへ変更してください。利用可能なモデルはCodexのモデル選択で確認し、OpenViViを再接続してから指示を再送してください"
        }
        "unauthorized" => "Codex CLIのログイン状態を確認して再接続してください",
        "usageLimitExceeded" => {
            "Codexの利用上限・利用可能状態を確認してください。解消後に利用者が再送してください"
        }
        "contextWindowExceeded" => {
            "指示や会話を短くするか、新しい会話を開始して利用者が再送してください"
        }
        "sandboxError" => "作業フォルダーとCodexのサンドボックス設定・アクセス権を確認してください",
        "badRequest" => "指示、モデル、要求設定を確認し、修正後に利用者が再送してください",
        _ => {
            "Codex CLIの認証・利用状況・通信状態を確認してください。状態確認後、必要なら利用者が再送してください"
        }
    }
}

fn normalize_cwd(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir().unwrap_or_default().join(path)
        }
    })
}

fn terminate_child_gracefully(mut child: Child, grace: Duration) {
    thread::spawn(move || {
        let deadline = Instant::now() + grace;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => return,
                Err(_) => break,
                Ok(None) if Instant::now() >= deadline => break,
                Ok(None) => thread::sleep(Duration::from_millis(20)),
            }
        }
        let _ = child.kill();
        let _ = child.wait();
    });
}

fn terminate_child(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn codex_app_server_command() -> Command {
    #[cfg(windows)]
    {
        let mut command = Command::new("cmd.exe");
        command.args([
            "/d",
            "/c",
            "call",
            "codex.cmd",
            "app-server",
            "--listen",
            "stdio://",
        ]);
        command
    }
    #[cfg(not(windows))]
    {
        let mut command = Command::new("codex");
        command.args(["app-server", "--listen", "stdio://"]);
        command
    }
}

fn wslg_needs_ime_setup() -> bool {
    cfg!(target_os = "linux")
        && Path::new("/mnt/wslg").exists()
        && ["GTK_IM_MODULE", "QT_IM_MODULE", "XMODIFIERS"]
            .iter()
            .all(|name| std::env::var_os(name).is_none())
}

impl Drop for AgentPane {
    fn drop(&mut self) {
        self.stdin.take();
        if let Some(mut child) = self.child.take() {
            terminate_child_bounded(&mut child, CHILD_GRACE);
        }
    }
}

fn terminate_child_bounded(child: &mut Child, grace: Duration) {
    let deadline = Instant::now() + grace;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return,
            Err(_) => break,
            Ok(None) if Instant::now() >= deadline => break,
            Ok(None) => thread::sleep(Duration::from_millis(20)),
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_button_hides_pane_without_disconnecting_or_clearing_state() {
        use eframe::egui::{Event, PointerButton, Pos2, RawInput, Rect, vec2};
        let ctx = Context::default();
        let mut pane = AgentPane::default();
        pane.open = true;
        pane.connected = true;
        pane.input_focused = true;
        pane.input = "未送信の指示".into();
        pane.thread_id = Some("thread".into());
        pane.current_turn_id = Some("turn".into());
        pane.turn_state = TurnState::Running;
        pane.add_message(MessageRole::Assistant, "応答中");
        let mut tab = super::super::Tab::default();
        let mut draw = |pane: &mut AgentPane, events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 760.))),
                    events,
                    ..Default::default()
                },
                |ctx| pane.show(ctx, &mut tab),
            );
        };
        draw(&mut pane, vec![]);
        let pos = pane.close_rect.unwrap().center();
        draw(
            &mut pane,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        assert!(!pane.open);
        assert!(pane.connected);
        assert_eq!(pane.current_turn_id.as_deref(), Some("turn"));
        assert_eq!(pane.turn_state, TurnState::Running);
        assert_eq!(pane.input, "未送信の指示");
        assert_eq!(pane.messages[0].text, "応答中");
    }

    #[test]
    fn failed_turn_displays_server_error_and_category() {
        let error = serde_json::json!({
            "message": "Account usage limit reached",
            "codexErrorInfo": "usageLimitExceeded",
            "additionalDetails": "Retry later"
        });
        assert_eq!(
            format_turn_error(Some(&error), Some("turn_123")),
            "ターン実行／turn/completedで失敗: ターンID turn_123: 分類 usageLimitExceeded: Account usage limit reached。追加情報: Retry later。次の操作: Codexの利用上限・利用可能状態を確認してください。解消後に利用者が再送してください。"
        );
    }

    #[test]
    fn failed_turn_without_details_is_explicit() {
        assert_eq!(
            format_turn_error(None, None),
            "ターン実行／turn/completedで失敗: App Serverのturn/completedがfailedを返しましたが、turn.error詳細はありません。次の操作: Codex CLIの認証・利用状況・通信状態を確認し、必要なら利用者が再送してください。"
        );
    }

    #[test]
    fn unsupported_model_error_extracts_message_code_and_recovery() {
        let wrapped = serde_json::json!({
            "type": "error",
            "status": 400,
            "error": "invalid_request_error",
            "message": "The 'gpt-6-luna' model is not supported when using Codex with a ChatGPT account.",
            "code": "model_not_found",
            "subreason": "model_not_in_accessible_catalog"
        });
        let error = serde_json::json!({
            "message": wrapped.to_string(),
            "codexErrorInfo": {"other": wrapped}
        });
        let status = format_turn_error(Some(&error), Some("turn-test"));
        assert!(status.contains("The 'gpt-6-luna' model is not supported"));
        assert!(status.contains("model_not_found"));
        assert!(!status.contains("invalid_request_error"));
        assert!(status.contains("Codex CLIのモデル設定"));
    }

    #[test]
    fn app_server_error_identifies_phase_retry_and_details() {
        let params = serde_json::json!({
            "willRetry": true,
            "error": {
                "message": "Upstream unavailable",
                "codexErrorInfo": "httpConnectionFailed",
                "additionalDetails": "HTTP 503"
            }
        });
        let text = format_app_server_error(Some(&params));
        assert!(text.contains("ターン実行／App Server error通知"));
        assert!(text.contains("HTTP 503"));
        assert!(text.contains("サーバーが再試行中"));
    }

    #[test]
    fn request_kind_names_the_failed_operation() {
        assert_eq!(PendingKind::Initialize.label(), "initialize（接続初期化）");
        assert_eq!(
            PendingKind::StartTurn {
                prompt: String::new()
            }
            .label(),
            "turn/start（指示送信）"
        );
    }

    #[test]
    fn draft_is_kept_when_no_thread_is_ready() {
        let mut pane = AgentPane::default();
        pane.input = "指示を保持".into();
        pane.send_prompt();
        assert_eq!(pane.input, "指示を保持");
        assert!(pane.messages.is_empty());
        assert_eq!(pane.turn_state, TurnState::Idle);
    }

    #[test]
    fn whitespace_only_draft_is_not_sent_or_cleared() {
        let mut pane = AgentPane::default();
        pane.input = "  \n  ".into();
        pane.send_prompt();
        assert_eq!(pane.input, "  \n  ");
        assert!(pane.messages.is_empty());
    }

    #[test]
    fn chat_keeps_user_and_streaming_assistant_messages_separate() {
        let mut pane = AgentPane::default();
        pane.add_message(MessageRole::User, "**確認してください**");
        pane.add_message(MessageRole::Assistant, "");
        pane.append_assistant_delta("## 結果\n");
        pane.append_assistant_delta("- 完了");
        assert_eq!(pane.messages.len(), 2);
        assert_eq!(pane.messages[0].role, MessageRole::User);
        assert_eq!(pane.messages[0].text, "**確認してください**");
        assert_eq!(pane.messages[1].role, MessageRole::Assistant);
        assert_eq!(pane.messages[1].text, "## 結果\n- 完了");
    }
}
