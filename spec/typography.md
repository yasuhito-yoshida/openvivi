# OpenViVi 全体フォント仕様

本書をフォントの共通基準とする。screen.md、ui-layout.md、markdown-viewer.mdの書体・文字サイズ指定より優先する。UI-FONT-04は今回のユーザー指示により実装対象となった。Codex接続は引き続き設計のみ。

## FONT-01 書体とウェイト

- UIとMarkdownの通常文章は同じプロポーショナルフォントの組み合わせを使う。欧文はSegoe UI Regular、日本語はYu Gothic UI Regularを優先する。
- 日本語の代替はMeiryo UI Regular、LinuxではNoto Sans CJK Regularとする。利用可能なOSのフォントだけ読み込み、配布物へ無断で同梱しない。
- TTCファイルはファミリー名とウェイト400を確認し、明示したフェイスを選ぶ。先頭フェイスを一律選択しない。YuGothM.ttcはindex 1がYu Gothic UI Regular、meiryo.ttcはindex 2がMeiryo UI Regular。YuGothR.ttcのindex 0は一般本文用Yu Gothic、index 1はSemilightのため通常UIには採用しない。
- 通常文をLightやSemilightにしない。見出しと強調は同じ系統で太字を表現する。
- ソース本文とコードは等幅フォント。既存のMS Gothicを維持し、日本語代替はNoto Sans CJK Regularを利用する。

## FONT-02 共通サイズ

単位は論理px。src/appearance.rsを唯一のサイズ定義元とする。役割を分け、画面ごとの独自サイズを増やさない。

| 役割 | 既定サイズ | 適用範囲 |
| --- | ---: | --- |
| UI本文 | 16 | メニュー、ダイアログ、入力、タブ、状態、結果、ツールチップ、vi/ex入力 |
| UI見出し | 20 | ダイアログ・情報画面の見出し |
| Markdown本文 | 18 | 段落、リスト、表、引用、リンク |
| Markdown見出し1～6 | 32 / 28 / 24 / 22 / 20 / 18 | 見出し階層 |
| 表示用コード | 18 | Markdownのコード、印刷プレビュー |
| ソース本文 | 30 | エディタ本文、行番号、ルーラー |

UI文字サイズを拡大した場合、Markdown本文はUI＋2、見出しも同じ増分で拡大する。コードの表示文字も同じ増分を使う。本文エディタ30の設定は独立する。すべての通常文字は濃いグレーを既定とし、無効項目だけ淡くする。

## FONT-03 配置と倍率

- OS倍率・アプリ倍率の適用は1回。フォントを画像として拡大しない。
- 行高は実際のフォントメトリクスから計算し、UI操作行は上下合計12以上の余白を確保する。
- Markdownは18pxを基準に段落・リストの余白、表の列幅、コード領域を計算する。縮小して領域に押し込まない。
- 書体を変更してもダイアログが拡大し続けない。BUG-DIALOG-001の回帰テストを維持する。
- 実際に読み込んだファミリー、フェイス番号、ウェイト、代替の有無は「ヘルプ → バージョン情報」のフォント情報で確認できるようにする。

## FONT-04 検証

1. UIとMarkdownが同じ日本語UIフェイスを使う。フォント情報とTTCのメタデータで確認する。
2. Regular400を選び、Semilight350と一般本文用Yu Gothicを既定にしない。
3. Markdown本文18、コード18、見出し階層とUI16を共通定義から適用する。
4. Markdownの日本語、欧文、太字、斜体、表、引用、コードを実画面で確認する。
5. 書体変更後もテストとClippyが通り、ダイアログの連続描画で幅・位置が変動しない。


## 実装結果

UIとMarkdownの日本語にYu Gothic UI Regular（YuGothM.ttc、face 1、weight 400）、欧文にSegoe UI Regular（face 0、weight 400）を選択したことを現在の環境で確認した。一般本文用Yu Gothicを取り違えないようメタデータを検証する。

[修正後のMarkdownとUIの実行画面](typography-preview.png) を掲載する。書体・役割サイズと、変更後のダイアログ安定化を自動テストする。Windowsの個別システムフォント設定を自動取得する機能は今回の対応範囲に含めない。
