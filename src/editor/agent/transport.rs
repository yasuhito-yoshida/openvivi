use super::errors::diagnostic;
use super::*;

impl AgentPane {
    pub(super) fn connect(&mut self, ctx: &Context, requested_cwd: &Path) {
        if self.connected {
            return;
        }
        self.load_sessions();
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
    pub(super) fn disconnect(&mut self, ctx: &Context) {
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
        if let Some(thread_id) = self.thread_id.clone() {
            self.remember_conversation(&thread_id, None);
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
    pub(super) fn expire_requests(&mut self) {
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
                        if let Some(thread_id) = self.thread_id.clone() {
                            self.remember_conversation(&thread_id, None);
                        }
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
    pub(super) fn close_transport(&mut self) {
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
pub(super) fn wslg_needs_ime_setup() -> bool {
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
