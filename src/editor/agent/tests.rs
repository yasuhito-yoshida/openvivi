use super::errors::*;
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
#[allow(clippy::field_reassign_with_default)]
fn codex_composer_uses_panel_width_and_keeps_actions_visible_in_short_windows() {
    use eframe::egui::{Pos2, RawInput, Rect, vec2};
    use std::path::PathBuf;

    let ctx = Context::default();
    let mut pane = AgentPane::default();
    pane.open = true;
    pane.connected = true;
    pane.thread_id = Some("thread-layout".into());
    pane.turn_state = TurnState::Running;
    pane.attach_current_file = true;
    pane.attach_selection = true;
    pane.messages = (0..12)
        .map(|index| ChatMessage {
            role: if index % 2 == 0 {
                MessageRole::User
            } else {
                MessageRole::Assistant
            },
            text: format!("長い会話本文 {index} ").repeat(12),
        })
        .collect();
    let long_name = "long-attachment-path-".repeat(12);
    let mut tab = super::super::Tab {
        doc: super::super::Document::new_for_path(
            std::env::temp_dir()
                .join(PathBuf::from(long_name))
                .join("document.md"),
        ),
        ..Default::default()
    };
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(900., 260.));
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ctx| pane.show(ctx, &mut tab),
    );

    let input = pane.input_rect.expect("指示入力欄が描画される");
    let send = pane.send_rect.expect("送信操作が描画される");
    let stop = pane.stop_rect.expect("停止操作が描画される");
    assert!(input.max.y <= screen.max.y, "入力欄が画面外: {input:?}");
    assert!(send.max.y <= screen.max.y, "送信操作が画面外: {send:?}");
    assert!(stop.max.y <= screen.max.y, "停止操作が画面外: {stop:?}");
    assert!(input.max.y <= send.min.y, "操作欄が入力欄へ重なる");
    assert!(input.width() >= 350., "入力幅が狭い: {}", input.width());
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
    pane.send_prompt(&[]);
    assert_eq!(pane.input, "指示を保持");
    assert!(pane.messages.is_empty());
    assert_eq!(pane.turn_state, TurnState::Idle);
}

#[test]
fn whitespace_only_draft_is_not_sent_or_cleared() {
    let mut pane = AgentPane::default();
    pane.input = "  \n  ".into();
    pane.send_prompt(&[]);
    assert_eq!(pane.input, "  \n  ");
    assert!(pane.messages.is_empty());
}

#[test]
fn attached_content_is_sent_as_a_snapshot_under_read_only_sandbox() {
    let attachment = super::attachments::Attachment::current_file(
        Some(std::path::Path::new("/workspace/notes.md")),
        "送信時点の本文",
        true,
    );
    let params = super::protocol::start_turn_params("thread-1", "確認してください", &[attachment]);
    assert_eq!(params["threadId"], "thread-1");
    assert_eq!(params["input"].as_array().unwrap().len(), 2);
    assert!(
        params["input"][1]["text"]
            .as_str()
            .unwrap()
            .contains("送信時点の本文")
    );
    assert_eq!(params["sandboxPolicy"]["type"], "readOnly");
    assert_eq!(params["sandboxPolicy"]["access"]["type"], "fullAccess");
}

#[test]
fn reconnect_turn_lookup_confirms_only_the_matching_turn_terminal_state() {
    use std::time::Instant;

    let check = |turns: serde_json::Value| {
        let mut pane = AgentPane::default();
        pane.connected = true;
        pane.thread_id = Some("thread-saved".into());
        pane.thread_cwd = Some(std::path::PathBuf::from("/workspace/project"));
        pane.current_turn_id = Some("turn-saved".into());
        pane.turn_state = TurnState::Unknown;
        pane.input = "未送信の次の指示".into();
        pane.add_message(MessageRole::User, "前回の指示");
        pane.add_message(MessageRole::Assistant, "応答の途中");
        pane.pending.insert(
            41,
            PendingRequest {
                kind: PendingKind::ReadTurns,
                started: Instant::now(),
                timeout: REQUEST_TIMEOUT,
            },
        );

        pane.handle_line(
            &serde_json::json!({"jsonrpc":"2.0", "id":41, "result":{"data":turns}}).to_string(),
        );
        pane
    };

    let pane = check(serde_json::json!([
        {"id":"other-turn", "status":"running"},
        {"id":"turn-saved", "status":"completed"}
    ]));
    assert_eq!(pane.turn_state, TurnState::Idle);
    assert_eq!(pane.current_turn_id, None);
    assert!(pane.status.contains("ターン完了"));
    assert_eq!(pane.messages.len(), 2);
    assert_eq!(pane.input, "未送信の次の指示");
    assert!(pane.pending.is_empty());

    let interrupted = check(serde_json::json!([
        {"id":"turn-saved", "status":"interrupted"}
    ]));
    assert_eq!(interrupted.turn_state, TurnState::Idle);
    assert!(interrupted.status.contains("ターン中断"));
    assert_eq!(interrupted.current_turn_id, None);

    let failed = check(serde_json::json!([
        {
            "id":"turn-saved",
            "status":"failed",
            "error":{"message":"保存済みターンの失敗", "codexErrorInfo":"testFailure"}
        }
    ]));
    assert_eq!(failed.turn_state, TurnState::Idle);
    assert!(failed.status.contains("保存済みターンの失敗"));
    assert_eq!(failed.current_turn_id, None);
}

#[test]
fn reconnect_turn_lookup_keeps_running_and_uncertain_states_without_resending() {
    use std::time::Instant;

    let restore = |turns: serde_json::Value| {
        let mut pane = AgentPane::default();
        pane.connected = true;
        pane.thread_id = Some("thread-saved".into());
        pane.current_turn_id = Some("turn-saved".into());
        pane.turn_state = TurnState::Unknown;
        pane.input = "未送信の指示".into();
        pane.pending.insert(
            42,
            PendingRequest {
                kind: PendingKind::ReadTurns,
                started: Instant::now(),
                timeout: REQUEST_TIMEOUT,
            },
        );
        pane.handle_line(
            &serde_json::json!({"jsonrpc":"2.0", "id":42, "result":{"data":turns}}).to_string(),
        );
        pane
    };

    let running = restore(serde_json::json!([
        {"id":"turn-saved", "status":"inProgress"}
    ]));
    assert_eq!(running.turn_state, TurnState::Running);
    assert_eq!(running.current_turn_id.as_deref(), Some("turn-saved"));
    assert_eq!(running.input, "未送信の指示");
    assert!(running.pending.is_empty());

    for turns in [
        serde_json::json!([{"id":"turn-saved", "status":"futureStatus"}]),
        serde_json::json!([{"id":"different-turn", "status":"completed"}]),
        serde_json::json!([]),
    ] {
        let uncertain = restore(turns);
        assert_eq!(uncertain.turn_state, TurnState::Unknown);
        assert_eq!(uncertain.current_turn_id.as_deref(), Some("turn-saved"));
        assert!(uncertain.status.contains("結果未確定"));
        assert_eq!(uncertain.input, "未送信の指示");
        assert!(uncertain.pending.is_empty());
        assert!(uncertain.messages.is_empty());
    }

    let mut query_failed = AgentPane::default();
    query_failed.connected = true;
    query_failed.thread_id = Some("thread-saved".into());
    query_failed.current_turn_id = Some("turn-saved".into());
    query_failed.turn_state = TurnState::Unknown;
    query_failed.input = "未送信の指示".into();
    query_failed.pending.insert(
        43,
        PendingRequest {
            kind: PendingKind::ReadTurns,
            started: Instant::now(),
            timeout: REQUEST_TIMEOUT,
        },
    );
    query_failed.handle_line(
        &serde_json::json!({
            "jsonrpc":"2.0", "id":43,
            "error":{"message":"turn list unavailable"}
        })
        .to_string(),
    );
    assert_eq!(query_failed.turn_state, TurnState::Unknown);
    assert_eq!(query_failed.current_turn_id.as_deref(), Some("turn-saved"));
    assert!(query_failed.status.contains("結果は未確定"));
    assert_eq!(query_failed.input, "未送信の指示");
    assert!(query_failed.messages.is_empty());
    assert!(query_failed.pending.is_empty());
}

#[test]
fn restored_thread_history_rebuilds_public_messages_in_order_and_stages_changes_unselected() {
    let mut pane = AgentPane::default();
    pane.thread_cwd = Some(std::env::temp_dir());
    let first = serde_json::json!({
        "id":"turn-1",
        "items":[
            {"type":"userMessage", "content":[{"type":"text", "text":"最初の指示"}]},
            {"type":"agentMessage", "text":"最初の回答", "phase":"final_answer"}
        ]
    });
    let latest = serde_json::json!({
        "id":"turn-2",
        "items":[
            {"type":"userMessage", "content":[{"type":"text", "text":"次の指示"}]},
            {"type":"agentMessage", "text":"次の回答", "phase":"final_answer"},
            {"type":"fileChange", "status":"completed", "changes":[{
                "path":"codex-proposal.txt", "kind":"add", "diff":"@@ -0,0 +1 @@\n+proposal"
            }]}
        ]
    });
    pane.restore_thread_messages(&[latest, first]);

    assert_eq!(pane.messages.len(), 4);
    assert_eq!(pane.messages[0].text, "最初の指示");
    assert_eq!(pane.messages[1].text, "最初の回答");
    assert_eq!(pane.messages[2].text, "次の指示");
    assert_eq!(pane.messages[3].text, "次の回答");
    assert_eq!(pane.changes.len(), 1);
    assert!(!pane.changes[0].selected);
}

#[test]
fn live_file_change_items_are_thread_scoped_and_paths_are_kept_inside_working_folder() {
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    let root = std::env::temp_dir().join(format!(
        "openvivi-agent-live-change-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();
    let outside = root.with_extension("outside.txt");
    fs::write(&outside, "outside").unwrap();
    let mut pane = AgentPane::default();
    pane.thread_id = Some("thread-current".into());
    pane.current_turn_id = Some("turn-current".into());
    pane.thread_cwd = Some(root.clone());
    let event = |thread: &str, path: &std::path::Path| {
        serde_json::json!({
            "params": {
                "threadId": thread,
                "turnId":"turn-current",
                "item": {"id":"file-change-1", "type":"fileChange", "status":"inProgress", "changes":[{
                    "path":path, "kind":"update", "diff":"@@ -1 +1 @@\\n-old\\n+new"
                }]}
            }
        })
    };
    pane.collect_live_file_changes(&event("other-thread", &root.join("ignored.md")));
    assert!(pane.changes.is_empty());
    pane.collect_live_file_changes(&event("thread-current", &root.join("kept.md")));
    pane.collect_live_file_changes(&event("thread-current", &outside));
    assert_eq!(pane.changes.len(), 1);
    assert!(pane.changes[0].path.ends_with("kept.md"));
    assert!(!pane.changes[0].selected);
    let completed = serde_json::json!({
        "params": {
            "threadId":"thread-current",
            "turnId":"turn-current",
            "item": {"id":"file-change-1", "type":"fileChange", "status":"completed", "changes":[{
                "path":root.join("kept.md"), "kind":"update", "diff":"final diff"
            }]}
        }
    });
    pane.collect_live_file_changes(&completed);
    assert_eq!(pane.changes.len(), 1);
    assert_eq!(pane.changes[0].diff, "final diff");
    assert_eq!(pane.changes[0].status, "completed");
    fs::remove_file(outside).unwrap();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn selected_file_diffs_apply_atomically_to_open_buffers_and_undo_without_saving() {
    use crate::editor::{Document, Tab};
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    let root = std::env::temp_dir().join(format!(
        "openvivi-agent-diff-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();
    let first_path = root.join("first.md");
    let second_path = root.join("second.md");
    fs::write(&first_path, "one\ntwo\n").unwrap();
    fs::write(&second_path, "alpha\nbeta\n").unwrap();
    let first = Tab {
        doc: Document::load(&first_path).unwrap(),
        ..Default::default()
    };
    let second = Tab {
        doc: Document::load(&second_path).unwrap(),
        ..Default::default()
    };

    let mut pane = AgentPane::default();
    pane.thread_cwd = Some(root.clone());
    pane.changes = vec![
        changes::Change {
            item_id: "item-1".into(),
            path: first_path.clone(),
            kind: "update".into(),
            diff: "@@ -1,2 +1,2 @@\n one\n-two\n+updated".into(),
            selected: true,
            status: "completed".into(),
        },
        changes::Change {
            item_id: "item-2".into(),
            path: second_path.clone(),
            kind: "update".into(),
            diff: "@@ -1,2 +1,2 @@\n alpha\n-beta\n+changed".into(),
            selected: true,
            status: "completed".into(),
        },
    ];
    pane.apply_changes_requested = true;
    let mut tabs = [first, second];
    pane.changes[0].status = "inProgress".into();
    pane.apply_selected_changes(&Context::default(), &mut tabs);
    assert_eq!(tabs[0].doc.text, "one\ntwo\n");
    assert_eq!(tabs[1].doc.text, "alpha\nbeta\n");
    assert!(tabs[0].edit.undo.is_empty());
    assert!(tabs[1].edit.undo.is_empty());
    pane.changes[0].status = "completed".into();
    pane.apply_changes_requested = true;
    pane.apply_selected_changes(&Context::default(), &mut tabs);

    assert_eq!(tabs[0].doc.text, "one\nupdated\n");
    assert_eq!(tabs[1].doc.text, "alpha\nchanged\n");
    assert_eq!(tabs[0].edit.undo.len(), 1);
    assert_eq!(tabs[1].edit.undo.len(), 1);
    assert_eq!(fs::read_to_string(&first_path).unwrap(), "one\ntwo\n");
    assert_eq!(fs::read_to_string(&second_path).unwrap(), "alpha\nbeta\n");
    tabs[0].history(&Context::default(), false);
    tabs[1].history(&Context::default(), false);
    assert_eq!(tabs[0].doc.text, "one\ntwo\n");
    assert_eq!(tabs[1].doc.text, "alpha\nbeta\n");
    pane.changes[0].status = "completed".into();
    pane.changes[1].status = "completed".into();
    pane.changes[0].selected = true;
    pane.changes[1].selected = true;
    pane.changes[1].diff = "@@ -1,2 +1,2 @@\n wrong\n-beta\n+changed".into();
    pane.apply_changes_requested = true;
    pane.apply_selected_changes(&Context::default(), &mut tabs);
    assert_eq!(tabs[0].doc.text, "one\ntwo\n");
    assert_eq!(tabs[1].doc.text, "alpha\nbeta\n");
    assert!(tabs[0].edit.undo.is_empty());
    assert!(tabs[1].edit.undo.is_empty());
    assert!(pane.status.contains("差分全体を適用しません"));
    fs::write(&second_path, "external\nbeta\n").unwrap();
    pane.changes[1].diff = "@@ -1,2 +1,2 @@\n alpha\n-beta\n+changed".into();
    pane.apply_changes_requested = true;
    pane.apply_selected_changes(&Context::default(), &mut tabs);
    assert_eq!(tabs[0].doc.text, "one\ntwo\n");
    assert_eq!(tabs[1].doc.text, "alpha\nbeta\n");
    assert!(tabs[0].edit.undo.is_empty());
    assert!(tabs[1].edit.undo.is_empty());
    assert!(pane.status.contains("ディスク上で変更"), "{}", pane.status);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn created_file_diff_stays_an_unsaved_document_until_user_saves() {
    use crate::editor::{Document, Tab};
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    let root = std::env::temp_dir().join(format!(
        "openvivi-agent-create-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();
    let path = root.join("new.md");
    let tab = Tab {
        doc: Document::new_for_path(path.clone()),
        ..Default::default()
    };
    let mut pane = AgentPane::default();
    pane.thread_cwd = Some(root.clone());
    pane.changes.push(changes::Change {
        item_id: "item-new".into(),
        path: path.clone(),
        kind: "add".into(),
        diff: "@@ -0,0 +1 @@\n+new document".into(),
        selected: true,
        status: "completed".into(),
    });
    pane.apply_changes_requested = true;
    let mut tabs = [tab];
    pane.apply_selected_changes(&Context::default(), &mut tabs);
    assert_eq!(tabs[0].doc.text, "new document");
    assert!(tabs[0].doc.dirty());
    assert!(!path.exists());
    fs::remove_dir_all(root).unwrap();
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
