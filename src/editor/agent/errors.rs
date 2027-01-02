pub(super) fn diagnostic(phase: &str, cause: &str, next: &str) -> String {
    format!("{phase}で失敗: {cause}。次の操作: {next}。")
}

pub(super) fn format_app_server_error(params: Option<&serde_json::Value>) -> String {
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
pub(super) fn format_turn_error(
    error: Option<&serde_json::Value>,
    turn_id: Option<&str>,
) -> String {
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
pub(super) fn normalize_error_message(raw: &str) -> (String, Option<String>, Option<String>) {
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
pub(super) fn error_category(error: &serde_json::Value) -> Option<String> {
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
pub(super) fn format_error_parts(
    message: &str,
    category: Option<&str>,
    details: Option<&str>,
) -> String {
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
pub(super) fn turn_error_action(category: Option<&str>) -> &'static str {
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
