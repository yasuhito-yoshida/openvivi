# OpenViVi 仕様書ガイド

この索引は、期待動作と受け入れ条件を定める仕様書、および調査・参考資料への入口です。仕様は実装状態の記録も含みますが、実装済み範囲と未完了項目の一覧は [docs/unimplemented.md](../docs/unimplemented.md) を参照してください。

## 目的から探す

| 知りたいこと | 入口 |
| --- | --- |
| プラットフォーム要件とOS別の確認条件 | [対応プラットフォーム](platforms.md) |
| 文書・タブの基本動作と機能間の関係 | [エディタ](editor.md) |
| 画面配置、寸法、画面ごとの要件 | [画面](screen.md) |
| メニュー、キー、コマンド、有効条件 | [メニュー・コマンド](menu.md) |
| 原版アイコンとツールバーの対応 | [ツールバー](toolbar.md) |
| 新しい要件と、検証すべき受け入れ条件 | 各機能仕様の「受け入れ条件」。変更時の手順は末尾の [仕様を変更するとき](#仕様を変更するとき) |

基本から読む場合は、platforms.md、editor.md、screen.md、menu.mdの順に確認し、変更対象の詳細仕様へ進みます。書体を変更・参照するときは [全体フォント仕様](typography.md) も確認してください。

## 基本仕様

| 文書 | 役割 |
| --- | --- |
| [platforms.md](platforms.md) | Windows・Ubuntuネイティブ動作、共通要件、OS別受け入れ条件 |
| [editor.md](editor.md) | 文書管理・マルチタブと機能仕様への案内 |
| [screen.md](screen.md) | メイン画面、ダイアログ、プレビュー、ペインの配置 |
| [menu.md](menu.md) | メニュー項目、キー、コマンドID、有効条件、実行結果 |
| [toolbar.md](toolbar.md) | T01～T35の原版図柄と、T36以降の追加アイコン・配置 |
| [test-strategy.md](test-strategy.md) | 受け入れ条件を自動テスト・手動確認へ漏れなく割り当てる構成設計 |

## 機能仕様

| 分野 | 文書 | 主な範囲 |
| --- | --- | --- |
| 設定・表示 | [settings.md](settings.md) | 設定項目、既定値、適用・取消、保存形式。設定画面は追加仕様・未実装 |
| 設定・表示 | [typography.md](typography.md) | 書体、ウェイト、役割別サイズ、フォント確認。共通の基準文書 |
| 設定・表示 | [syntax-highlighting.md](syntax-highlighting.md) | C23 / Python 3 / Bashの予約語・コメント色、言語判定、カラー設定 |
| 文書・保存 | [title-bar.md](title-bar.md) | タイトルバー、文字コード、改行形式、文書形式。基本タイトルバーとex改行変更は実装済み |
| ファイル | [file-dialogs.md](file-dialogs.md) | ファイル選択、最近のファイル、ピン留め |
| Vi / ex | [vi-mode.md](vi-mode.md) | Vi/Vim互換の製品基準・NORMAL互換表、INSERT/NORMAL、d/c演算子、ex `:set` 行番号option、コマンドライン、検索・置換 |
| Vi / ex | [vi-marks-ex.md](vi-marks-ex.md) | マーク登録・移動、行単位yank/put、NORMAL yy/count yank/p/Pは基本対応済み。残るマーク管理・s/g/v範囲連携は仕様設計済み、実装未完了 |
| 表示 | [markdown-viewer.md](markdown-viewer.md) | Markdown表示モード、描画、更新、フォーカス、リンク・画像、Codexとの幅連動 |
| エージェント | [codex-pane.md](codex-pane.md) | Codexペイン、接続、会話、入力、文書反映、承認と拡張範囲 |

## 調査・根拠資料

| 文書 | 位置づけ |
| --- | --- |
| [ViVi 4.03.005 検索・置換仕様書](ViVi_4.03.005_検索置換仕様書.md) | ユーザー提供の原資料。実測・資料記載・未検証を区別 |
| [vivi-compat-investigation.md](vivi-compat-investigation.md) | ViVi資料からの反映状況、文書上の不足、原資料自体の未確定事項 |
| [dialog-investigation.md](dialog-investigation.md) | ダイアログの幅・位置変動の調査とBUG-DIALOG-001の記録 |
| [ui-layout.md](ui-layout.md) | ダイアログ安定化・UIフォント改修の要件と経緯。現行基準はtypography.md |

調査資料は根拠や変更経緯を残す文書です。新しい期待動作の基準は、対応する機能仕様に記載します。ViVi原版について、未確認の内容を実測済みとして扱いません。

## 図・確認用サンプル

| 資料 | 用途 |
| --- | --- |
| [main-window.svg](main-window.svg) / [toolbar-map.svg](toolbar-map.svg) | T01～T35の設計図・位置索引 |
| [markdown-preview.svg](markdown-preview.svg) | T36の設計図 |
| [file-dialog.png](file-dialog.png) | 安定化修正後のファイル選択画面 |
| [recent-files-menu.png](recent-files-menu.png) / [pinned-files-menu.png](pinned-files-menu.png) | 最近のファイル・ピン留めの表示例 |
| [markdown-menu.png](markdown-menu.png) / [markdown-viewer.png](markdown-viewer.png) | Markdownメニューと表示例 |
| [typography-preview.png](typography-preview.png) | 共通フォント適用後の表示 |
| [vi-command.png](vi-command.png) | vi/exコマンド入力欄 |
| [syntax-c-sample.c](syntax-c-sample.c) | Cの予約語・コメント・文字列色分け確認用サンプル |
| [syntax-python-sample.py](syntax-python-sample.py) | Pythonの予約語・コメント・文字列色分け確認用サンプル |
| [syntax-bash-sample.sh](syntax-bash-sample.sh) | Bashの予約語・コメント・引用符色分け確認用サンプル |
| [main-window.png](main-window.png) / [tabs.png](tabs.png) | 開発時の画面記録。現在の受け入れ基準ではない |
| [markdown-demo.md](markdown-demo.md) | Markdown表示の確認用サンプル |

画像は設計図・実行画面・過去の記録を区別して参照してください。画面の期待動作と受け入れ条件は各仕様本文を優先します。

## 関連する入口

- [プロジェクトREADME](../README.md)：概要、最低限の起動・終了
- [利用者向け文書案内](../docs/README.md)：操作ガイドと実装状況への入口
- [操作ガイド](../docs/usage.md)：現在利用できる操作
- [未実装・部分対応・検証待ち一覧](../docs/unimplemented.md)：実装済み範囲、残る差、検証状況
- [開発ガイド](../AGENTS.md)：仕様駆動開発とコード構成

## 仕様を変更するとき

1. 関連仕様に期待動作、入力・結果、有効条件、失敗・取消時の動作を記載します。
2. 既存のT/M番号、画面番号、要件IDを使い、新しい要件には安定したIDを付けます。
3. 受け入れ条件に対応する自動テストまたは手動確認手順を用意します。
4. 実装・検証後、仕様、操作ガイド、未実装一覧、必要な図を同期し、実装済み・未実装・未検証を区別します。
5. 仕様書を追加・移動した場合は、この索引と関連リンクを更新します。
