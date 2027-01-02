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
