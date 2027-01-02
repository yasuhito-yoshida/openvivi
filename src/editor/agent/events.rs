use super::errors::{diagnostic, format_app_server_error, format_turn_error};
use super::*;

impl AgentPane {
    pub(super) fn collect_live_file_changes(&mut self, value: &serde_json::Value) {
        let params = &value["params"];
        if params
            .get("threadId")
            .and_then(|thread| thread.as_str())
            .is_some_and(|thread| self.thread_id.as_deref() != Some(thread))
            || params
                .get("turnId")
                .and_then(|turn| turn.as_str())
                .is_some_and(|turn| self.current_turn_id.as_deref() != Some(turn))
        {
            return;
        }
        if let Some(item) = params.get("item") {
            self.collect_file_changes(item);
        }
    }

    pub(super) fn restore_thread_messages(&mut self, turns: &[serde_json::Value]) {
        self.changes.clear();
        let mut restored = Vec::new();
        for turn in turns.iter().rev() {
            let Some(items) = turn.get("items").and_then(|items| items.as_array()) else {
                continue;
            };
            for item in items {
                match item.get("type").and_then(|value| value.as_str()) {
                    Some("userMessage") => {
                        let text = item
                            .get("content")
                            .and_then(|content| content.as_array())
                            .into_iter()
                            .flatten()
                            .filter_map(|content| {
                                content.get("text").and_then(|text| text.as_str())
                            })
                            .collect::<Vec<_>>()
                            .join("");
                        if !text.is_empty() {
                            restored.push(ChatMessage {
                                role: MessageRole::User,
                                text,
                            });
                        }
                    }
                    Some("agentMessage") => {
                        if let Some(text) = item.get("text").and_then(|text| text.as_str())
                            && !text.is_empty()
                            && item.get("phase").and_then(|phase| phase.as_str())
                                != Some("commentary")
                        {
                            restored.push(ChatMessage {
                                role: MessageRole::Assistant,
                                text: text.to_owned(),
                            });
                        }
                    }
                    Some("fileChange") => {
                        let previous_len = self.changes.len();
                        self.collect_file_changes(item);
                        for change in self.changes.iter_mut().skip(previous_len) {
                            change.selected = false;
                        }
                    }
                    _ => {}
                }
            }
        }
        if !restored.is_empty() {
            self.messages = restored;
        }
    }

    pub(super) fn handle_line(&mut self, line: &str) {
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
                    self.remember_conversation(thread_id, None);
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
                    self.remember_conversation(thread_id, None);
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
                if let Some(name) = result
                    .pointer("/thread/name")
                    .and_then(|value| value.as_str())
                    && let Some(thread_id) = self.thread_id.clone()
                {
                    self.remember_conversation(&thread_id, Some(name));
                }
                let thread_id = self.thread_id.clone().unwrap_or_default();
                self.history_turns.clear();
                self.history_pages = 0;
                self.request(
                    "thread/turns/list",
                    serde_json::json!({
                        "threadId": thread_id,
                        "limit": 50,
                        "sortDirection": "desc",
                        "itemsView": "full",
                        "cursor": null
                    }),
                    PendingKind::ReadTurns,
                    REQUEST_TIMEOUT,
                );
            }
            PendingKind::ReadTurns => {
                if let Some(turns) = result.get("data").and_then(|v| v.as_array()) {
                    self.history_turns.extend(turns.iter().cloned());
                }
                self.history_pages += 1;
                if let Some(cursor) = result.get("nextCursor").and_then(|value| value.as_str())
                    && !cursor.is_empty()
                    && self.history_pages < 100
                {
                    let thread_id = self.thread_id.clone().unwrap_or_default();
                    self.request(
                        "thread/turns/list",
                        serde_json::json!({
                            "threadId": thread_id,
                            "limit": 50,
                            "sortDirection": "desc",
                            "itemsView": "full",
                            "cursor": cursor
                        }),
                        PendingKind::ReadTurns,
                        REQUEST_TIMEOUT,
                    );
                    return;
                }
                if self.history_pages >= 100
                    && result
                        .get("nextCursor")
                        .and_then(|value| value.as_str())
                        .is_some()
                {
                    self.turn_state = TurnState::Unknown;
                    self.status = diagnostic(
                        "会話履歴／thread/turns/list",
                        "会話履歴が100ページを超えたため、末尾まで取得できませんでした",
                        "会話履歴の一部を表示しました。ターン状態は再確認してください",
                    );
                    let partial = std::mem::take(&mut self.history_turns);
                    self.restore_thread_messages(&partial);
                    return;
                }
                let turns = std::mem::take(&mut self.history_turns);
                self.restore_thread_messages(&turns);
                let matched = turns.iter().find(|turn| {
                    turn.get("id").and_then(|v| v.as_str()) == self.current_turn_id.as_deref()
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
                } else if self.turn_state == TurnState::Unknown {
                    self.status = diagnostic(
                        "会話状態照会／thread/turns/list",
                        "前回の送信結果が未確定ですが、照合できるターンIDがありません",
                        "会話履歴を確認してください。新しい指示は利用者が明示確認した場合だけ送信します",
                    );
                } else if self.turn_state == TurnState::Idle {
                    self.status = "接続済み".into();
                }
                if let Some(thread_id) = self.thread_id.clone() {
                    self.remember_conversation(&thread_id, None);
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
                    if let Some(thread_id) = self.thread_id.clone() {
                        self.remember_conversation(&thread_id, None);
                    }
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
                    if let Some(thread_id) = self.thread_id.clone() {
                        self.remember_conversation(&thread_id, None);
                    }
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
                if let Some(thread_id) = self.thread_id.clone() {
                    self.remember_conversation(&thread_id, None);
                }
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
                    self.remember_conversation(
                        id,
                        value
                            .pointer("/params/thread/name")
                            .and_then(|v| v.as_str()),
                    );
                }
            }
            "turn/started" => {
                if let Some(turn) = value.pointer("/params/turn") {
                    if let Some(id) = turn.get("id").and_then(|v| v.as_str()) {
                        self.current_turn_id = Some(id.to_owned());
                        if let Some(thread_id) = self.thread_id.clone() {
                            self.remember_conversation(&thread_id, None);
                        }
                    }
                    self.turn_state = TurnState::Running;
                    self.status = self.turn_state.label().into();
                }
            }
            "item/agentMessage/delta" | "item/completed" => {
                self.track_answer(value, method);
                if method == "item/completed" {
                    self.collect_live_file_changes(value);
                    return;
                }
                if let Some(delta) = value.pointer("/params/delta").and_then(|v| v.as_str()) {
                    self.append_assistant_delta(delta);
                }
            }
            "item/started" => {
                self.collect_live_file_changes(value);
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
                self.remember_completed_answer();
                self.turn_state = TurnState::Idle;
                self.current_turn_id = None;
                if let Some(thread_id) = self.thread_id.clone() {
                    self.remember_conversation(&thread_id, None);
                }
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
        if !is_command {
            let decision = params
                .get("availableDecisions")
                .and_then(|value| value.as_array())
                .and_then(|decisions| {
                    ["decline", "cancel"].into_iter().find(|candidate| {
                        decisions
                            .iter()
                            .any(|value| value.as_str() == Some(candidate))
                    })
                })
                .unwrap_or("decline");
            let has_decision = params
                .get("availableDecisions")
                .and_then(|value| value.as_array())
                .is_none_or(|decisions| {
                    decisions
                        .iter()
                        .any(|value| value.as_str() == Some(decision))
                });
            if !has_decision {
                self.send_server_error(
                    &id,
                    -32600,
                    "OpenViViはCodexによる直接ファイル変更を許可せず、差分案をアプリ内で確認します",
                );
                self.status = "Codex側の直接変更を拒否しました。差分案を確認してください".into();
                return;
            }
            let response = serde_json::json!({
                "jsonrpc": "2.0", "id": id,
                "result": { "decision": decision }
            });
            if let Some(stdin) = self.stdin.as_mut()
                && let Err(error) = writeln!(stdin, "{response}").and_then(|_| stdin.flush())
            {
                self.status = diagnostic(
                    "差分案／直接変更の拒否",
                    &format!("Codex側のファイル変更を拒否できませんでした: {error}"),
                    "接続状態を確認してください。差分は未適用です",
                );
                return;
            }
            self.status =
                "Codex側の直接変更を拒否しました。差分案はOpenViVi内で選択して適用できます".into();
            return;
        }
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
    pub(super) fn respond_approval(&mut self, id: &serde_json::Value, decision: &str) {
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
}
