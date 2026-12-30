# OpenViVi 仕様書ガイド

このディレクトリは、OpenViViの動作、画面、受け入れ条件、互換調査を管理します。仕様駆動開発の進め方は [開発ガイド](../AGENTS.md)、起動・終了は [プロジェクトREADME](../README.md)、詳しい操作は [操作ガイド](../docs/usage.md)、既知の実装差は [未実装項目一覧](../docs/unimplemented.md) を参照してください。

## 読む順序

1. [対応プラットフォーム仕様](platforms.md) と [エディタ仕様](editor.md) で文書管理とマルチタブの基本動作を確認します。
2. [画面仕様](screen.md) と [全体フォント仕様](typography.md) で表示の共通基準を確認します。
3. [メニュー・コマンド仕様](menu.md) で操作、有効条件、キャンセル・失敗時の動作を確認します。
4. 変更する機能の詳細仕様と受け入れ条件を確認します。

## 基本・機能仕様

| 文書 | 内容 |
| --- | --- |
| [platforms.md](platforms.md) | Windows・Ubuntuネイティブ動作の基本要件とOS別受け入れ条件 |
| [editor.md](editor.md) | 文書管理、マルチタブ、読み書き、各機能の入口 |
| [screen.md](screen.md) | メイン画面、ダイアログ、プレビュー、ペインの配置 |
| [settings.md](settings.md) | 設定画面、項目・既定値・適用範囲、保存・取消、OS別設定ファイル。追加仕様・未実装 |
| [title-bar.md](title-bar.md) | 独自タイトルバーの基本表示・操作（実装済み）と、追加タイトル情報・読込／保存文字コード・文書形式（未実装） |
| [typography.md](typography.md) | 全体共通の書体、ウェイト、役割別サイズ、フォント確認 |
| [menu.md](menu.md) | メニューとコマンドの動作、キー、有効条件 |
| [toolbar.md](toolbar.md) | T01～T35の原版図柄とT36以降の追加アイコン、配置、対応 |
| [file-dialogs.md](file-dialogs.md) | ファイル一覧付きダイアログ、最近のファイル最大10件、ピン留め |
| [vi-marks-ex.md](vi-marks-ex.md) | マーク登録・移動、exの管理と行アドレス拡張。仕様のみ・未実装 |
| [vi-mode.md](vi-mode.md) | 挿入開始、検索、ex入力、範囲付き置換、互換範囲 |
| [markdown-viewer.md](markdown-viewer.md) | テキスト／Markdown／2ペインの表示モード、更新、フォーカス、リンク・画像、Codexとの幅連動 |
| [codex-pane.md](codex-pane.md) | Codex専用右ペイン、共通接続、表示エリア、指示入力、接続・会話仕様 |

## 調査・原資料

| 文書 | 位置づけ |
| --- | --- |
| [ViVi 4.03.005 検索・置換仕様書](ViVi_4.03.005_検索置換仕様書.md) | ユーザー提供の原資料。実測・同梱ヘルプ・未検証を区別 |
| [dialog-investigation.md](dialog-investigation.md) | ダイアログの横方向拡大・移動の原因、比較実験、BUG-DIALOG-001の修正結果 |
| [ui-layout.md](ui-layout.md) | ダイアログ安定化とUIフォント改修の経緯・要件。フォントの共通基準はtypography.md |

原資料の観測結果と、OpenViViで採用する動作を分けて記録します。ViVi原版の未確認事項を実測済みとして扱いません。

## 実装状況の読み方

- ファイル選択、履歴、Vi/exの基本操作、Markdownプレビューの基本開閉、フォント統一、ダイアログ安定化は実装済みです。Markdownの3表示モードとCodex併用の幅連動は未実装です。対応範囲と制約は各仕様を確認してください。
- **Codex右ペインは基本接続UIを実装済みです。** 会話履歴、添付、差分・承認、Claude Codeアダプターなどの残りは各仕様と未実装一覧を参照してください。
- ViViScript全体やViVi/Vimの完全互換は対象にしていません。式置換やローマ字検索の対応範囲はvi-mode.mdに記載しています。
- 実装済みと、全OS・IME・プリンターなどでの実機検証済みは別に扱います。

フォントの指定が他の文書と重なる場合は、typography.mdを優先します。仕様とコードの差を見つけた場合は、実装に合わせて仕様を無条件に変更せず、ユーザーの意図と受け入れ条件から判断します。

## 画面図・確認用文書

| 資料 | 用途 |
| --- | --- |
| [main-window.svg](main-window.svg) ／ [toolbar-map.svg](toolbar-map.svg) | 既存T01～T35の設計図・位置索引 |
| [markdown-preview.svg](markdown-preview.svg) | 追加アイコンT36の設計図 |
| [file-dialog.png](file-dialog.png) | 安定化修正後のファイル選択画面 |
| [recent-files-menu.png](recent-files-menu.png) ／ [pinned-files-menu.png](pinned-files-menu.png) | 最近のファイルとピン留めのサブメニュー例 |
| [markdown-menu.png](markdown-menu.png) ／ [markdown-viewer.png](markdown-viewer.png) | Markdownメニューと左右分割表示 |
| [typography-preview.png](typography-preview.png) | 共通フォント適用後の表示 |
| [vi-command.png](vi-command.png) | vi/exコマンド入力欄 |
| [main-window.png](main-window.png) ／ [tabs.png](tabs.png) | 開発途中の実行画面。現在の全体表示は上記の新しい画像も参照 |
| [markdown-demo.md](markdown-demo.md) | Markdown表示の確認用サンプル |

画像は撮影時点の実装を示します。現在の受け入れ基準は仕様本文を確認してください。

## 仕様を変更するとき

1. 関連する仕様に期待動作、入力・結果、有効条件、失敗・取消時の動作を先に記載します。
2. 既存のT/M番号、画面番号、要件IDに対応するテストまたは手動確認手順を用意します。
3. 実装後に受け入れ条件と検証結果を照合し、実装済み・未実装・未検証を区別します。
4. 関連仕様、docs/の操作ガイドと未実装一覧、プロジェクトREADMEの入口、必要な画像を同期します。文書を追加・移動した場合はこの索引も更新します。
