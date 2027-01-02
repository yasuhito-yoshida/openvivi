use super::errors::diagnostic;
use super::*;

impl AgentPane {
    pub(super) fn request(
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
    pub(super) fn notify(&mut self, method: &str, params: serde_json::Value) -> bool {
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
    pub(super) fn send_prompt(&mut self, attachments: &[attachments::Attachment]) {
        if !self.connected || self.thread_id.is_none() || self.turn_state != TurnState::Idle {
            return;
        }
        let prompt = self.input.trim().to_owned();
        if prompt.is_empty() {
            return;
        }
        let thread_id = self.thread_id.clone().unwrap_or_default();
        let mut full_prompt = prompt.clone();
        for attachment in attachments {
            full_prompt.push_str(&format!(
                "\n\n--- {} ---\n{}\n--- 添付終わり ---",
                attachment.label, attachment.text
            ));
        }
        let Some(_) = self.request(
            "turn/start",
            start_turn_params(&thread_id, &prompt, attachments),
            PendingKind::StartTurn {
                prompt: full_prompt,
            },
            REQUEST_TIMEOUT,
        ) else {
            return;
        };
        self.input.clear();
        self.attach_current_file = false;
        self.attach_selection = false;
        self.turn_state = TurnState::Starting;
        self.status = "送信中".into();
        if let Some(thread_id) = self.thread_id.clone() {
            self.remember_conversation(&thread_id, None);
        }
    }
    pub(super) fn interrupt(&mut self) {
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
    pub(super) fn protocol_error(&mut self, phase: &str, cause: &str) {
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
    pub(super) fn preserve_inflight_prompt(&mut self) {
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
    pub(super) fn start_thread(&mut self) {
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
}

pub(super) fn start_turn_params(
    thread_id: &str,
    prompt: &str,
    attachments: &[attachments::Attachment],
) -> serde_json::Value {
    let mut input = vec![serde_json::json!({"type":"text", "text":prompt})];
    input.extend(attachments.iter().map(|attachment| attachment.input_item()));
    serde_json::json!({
        "threadId": thread_id,
        "input": input,
        "sandboxPolicy": {"type":"readOnly", "access":{"type":"fullAccess"}}
    })
}
