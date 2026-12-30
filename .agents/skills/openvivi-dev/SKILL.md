---
name: openvivi-dev
description: OpenViVi の Rust GUI、モード別キー操作、文書の読み書きの実装や不具合修正、回帰テストに使用する。
---

# OpenViVi の変更手順

1. AGENTS.md の仕様駆動開発に従い、spec/editor.md と関連する画面・コマンド仕様を読む。動作変更はコードに着手する前に仕様と受け入れ条件を更新する。
2. 仕様の T/M 番号や画面番号に対応する自動テストまたは手動確認手順を用意し、src/editor.rs の Editor::update から処理を追う。メニュー操作ではメニュー項目番号と内部コマンドIDの対応、GROUPSへの登録、有効条件、実描画を確認する。入力変換は src/editor/input.rs、アイコンとショートカットは src/editor/toolbar.rs、描画は src/editor/ui.rs、確認画面は src/editor/dialog.rs、読み書きと変更判定は src/document.rs を確認する。
3. キー変更では NORMAL の文字イベントが本文に混入しないことと INSERT に戻れることを確認する。保存変更では日本語の往復、失敗時の変更印、キャンセル後の保存先を確認する。
4. AGENTS.md の検証を実行し、受け入れ条件との対応を確認する。docs/usage.mdとdocs/unimplemented.mdを関連仕様に同期し、README.mdは起動・終了と入口リンクに保つ。対象仕様、実装内容、検証結果、未実装・未検証の差を報告する。
