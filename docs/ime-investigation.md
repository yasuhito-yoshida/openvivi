# IME-LOG-001 日本語入力の調査記録

対象は spec/codex-pane.md の AGENT-UI-A02・A04 と spec/editor.md の INSERT。以下の実機ログは修正前の記録。

## PLATFORM-IME-A01 修正後の自動検証

Windows の ime_focus_round_trip で修正前の「n日本語k漢字」を再現。本文によるフォーカスの取り直しを止め、ペインからウィンドウ全体への IMEAllowed と候補位置の上書きを削除した。修正後の診断テストでは確定開始位置が 0、3 となり「日本語漢字」の5文字だけが残った。診断4件で egui.reset は0件。本文復帰とペインを閉じた直後に platform_output.ime があり、無効化命令がないことを確認した。

通常テスト66件、診断テスト4件成功。合成イベントによる確認であり、修正後の Windows IME、Ubuntu X11、XWayland での実機入力は未検証。

## IME-EDIT-001 本文の確定時の改行

実機の Enter → Disabled → Commit → Disabled → Disabled を document_ime_enter_commits_without_newline で再生。修正前は「日本」「語」の各確定直後に改行が入った。egui 0.31.1 の TextEdit は変換中に IME イベントを先に処理し、残った Enter で改行する。本文の INSERT で同じフレームの確定に先行する Enter を除いた後は「日本語」が同じ行に残り、単独の Enter で改行した。Windows 自動テスト64件成功。修正後の実機 IME は未確認。

## 2026-12-31 Windows 実機ログの再確認（2回目）

target/ime-trace.log の起動後139.145秒までの113件を確認。時刻は秒。チャットと本文を2往復した。

| 操作 | 観測結果 |
| --- | --- |
| ペイン表示前の本文 | 9.664、12.698 に Commit(2) |
| 指示欄 | 29.714、32.898 に Commit(2)。欄は3→3、6→6文字。36.578 の通常 Enter で7文字 |
| 41.428 に本文へ | Text(1) 18回、IME通知なし |
| 81.045 に指示欄へ | 83.308 に Enabled と Preedit が再開。85.348 に Commit(3) で11→11文字 |
| 91.711 に本文へ | Text(1) 22回、IME通知なし |

指示欄の3回とも最初の変換範囲が畳まれ、後続の変換範囲から先頭1文字が外れた。確定計7文字と改行1文字に対し最終11文字。確定時は毎回 flag=true、chat_focus=false、doc_focus=true。今回も文字列の一致や表示上の消失は未判定。本文に戻った2回とも通知が止まり、指示欄で再開したことはペインの IMEAllowed 指示と整合する。

## 2026-12-31 Windows 実機ログの照合（1回目）

target/ime-trace.log（15:26:16 更新）を target/ime-test.log と比較。時刻は起動後の秒数。before/after は指示欄だけの文字数。

* ペインを開く前の本文では 5.816、8.317、9.950 秒に Commit を受信。
* 指示欄では 22.435、25.302、30.485、33.486 秒にすべて Enter → Disabled → Commit → Disabled → Disabled を受信。確定文字数は順に 2、2、2、4。欄の長さはそれぞれ 3→3、6→6、10→10、15→15。空の Preedit も Text もなく、下記の試行 B は今回の説明には使えない。自動テスト末尾の Preedit(0),Disabled,Enter とも異なる。
* 4回とも flag=true だが描画終了時は chat_focus=false、doc_focus=true。最初の Preedit(1) で選択両端が同じになり、次の Preedit(1) でさらに1文字増えた。確定計10文字と通常改行1文字に対して実際は15文字。各回の先頭1文字が置換対象から外れる挙動と一致する。文字列自体は記録しておらず、確定後の文字の一致や画面上の消失は判定できない。
* 37.565 秒に本文へ復帰。38.997～49.081 秒は Text(1) が16回、IME通知は0回。本文フォーカスと platform_ime は真だが、ペインは開いて flag=false。下記の明示的な無効化経路と一致する。platform_ime は egui の要求であり、OSの許可状態の実測値ではない。

## Windows での再生結果

作業中の変更を含む一時コピーで、既存の codex_instruction_focus_keeps_text_out_of_document と同じクリック操作後に Editor::draw へフレーム別に合成イベントを渡した。以下はテスト用の固定文字列。

| 入力順 | 指示欄 | カーソル両端 | チャットのフォーカスフラグ | 描画終了時の本文フォーカス | platform_output.ime 有り | IMEAllowed |
| --- | --- | --- | --- | --- | --- | --- |
| Enabled, Preedit(かな) | かな | 2,2 | 真 | 真 | 真 | 真 |
| Preedit(仮名) | かな仮名 | 4,2 | 真 | 真 | 真 | 真 |
| A. Disabled, Commit(仮名), Enter | かな仮名 | 4,4 | 真 | 真 | 真 | 真 |
| B. 空のPreedit, Disabled, Text(仮名), Enter | かな | 2,2 | 真 | 真 | 真 | 真 |
| 本文クリックを離した時と次のフレーム | A/Bとも直前と同じ | 同左の状態を維持 | 偽 | 真 | 真 | 偽 |

A と B は独立した試行。B はクリック後に空フレームを1回追加した。既存テストの候補確定部分は改行数のみ比較し、確定文字の保持を検査していない。

* 本文に戻ると src/editor/agent.rs の IMEAllowed(self.input_focused) がペイン表示中は毎フレーム偽になる。egui-winit 0.31.1 の lib.rs 865–870 は通常の許可状態が変化した時だけ OS を更新する。一方、1482 行の明示コマンドはそのキャッシュを更新せずウィンドウ全体に直接適用される。本文の許可要求と競合する経路を確認した。
* src/editor/ui.rs の本文がチャット操作中もフォーカスを要求する。egui 0.31.1 の text_edit/builder.rs 796–803 はフォーカス変化時に変換範囲を畳む。最初のかなが置換されず残る異常も観測した。
* B では空の Preedit が選択中の仮名を削除し、agent.rs の retain が同じフレームの Text を除外する。winit 0.30.13 の Windows 実装は通常 GCS_RESULTSTR を Commit として渡し、直前のカーソルなし Preedit は egui-winit で Disabled に変わる。B が報告環境で発生したとは断定できない。

## IME-LOG-002 実機での確認手順

Windows のプロジェクト直下で次を実行する。作成済みの診断版を起動し、終了まで待つ。ログは target/ime-trace-日時.log に毎回新規作成する。診断行には入力文字列を記録しない。標準エラーのその他の出力も含むので共有時は内容を確認する。

```powershell
pwsh -NoProfile -File .\ime-trace.ps1 -RunBuilt
```

1. 空の本文の INSERT で日本語を確定し、M09/T37 を開く。
2. 未接続の指示欄で「かな」を「仮名」に変換し Enter。確定文字だけが一度残り、改行・送信されないか確認する。別試行で変換をキャンセルして通知を比較する。
3. ペインを開いたまま本文をクリックして再変換する。本文にだけ確定できるか、IME 通知が止まるかを記録する。
4. チャットに戻ってもう一度変換し、ペインを閉じて本文で再試行する。診断版を終了する。

ソース更新後は -RunBuilt を外して再構築する。-BuildOnly は構築のみ、-TestOnly は本文と指示欄の合成イベントテスト。ビルドごとに target 配下へソースと egui 0.31.1 をコピーし、コピーだけに内部診断を加える。通常版でも OPENVIVI_IME_TRACE=1 で内部診断以外を標準エラーに出せる。

* receive → chat.raw → chat.before または body.before で加工前後を比較する。egui.commit は選択端 actual と IME の記録位置 expected、確定処理の条件 accepted を示す。egui.reset はフォーカス変化による変換範囲の解除。
* after、chat.end、次の follow=5～1 で commit_match を比較する。直近の確定文字と変換開始位置の部分文字列を比較し、None は比較対象外。次の確定で追跡を更新する。画面上の見え方は別途確認する。
* pane IMEAllowed は明示命令、platform_ime は egui の要求。os は Windows IMM の観測値で open、closed、no-context、no-focus を区別する。命令の反映は次の描画以降で確認する。OS の全通知を記録するものではない。
## IME-LOG-002 実機照合（2026-12-31 15:47）

日時付き ime-trace-20261231-154430-823.log はクリック等のみ。日本語入力は通常版の target/ime-trace.log にあり、egui 内部の判定行はない。

* 本文 pass 454 は Commit(3) 後に3文字で一致し、459 でも保持。確定時の改行は発生しなかった。
* 指示欄 pass 1324 と 1778 は Commit(3) と Commit(4)。いずれも chat.after と chat.end、その後の5描画で commit_match=Some(true)。この範囲では消失を再現せず、画面表示とそれ以降の一致は不明。
* pass 1119 と 1492 の変換開始時に gained=true、選択範囲は (1,1) と (5,5)。描画終了時は本文がフォーカスを取得。合計7文字の確定に対し9文字が残り、先頭文字が置換範囲から外れる現象が続いている。
* pass 1003 で IMEAllowed=true の後、1011 で no-context から open に復帰。本文に戻る 1893 で IMEAllowed=false と platform_ime=true が競合。2156 以降の通常文字入力はペイン表示中8件、閉じた後9件すべて os=no-context。本文復帰後も Windows の入力コンテキストが外れたままになることを確認した。
## IME-LOG-002 診断版（2026-12-31 15:52）

target/ime-trace-20261231-155120-576.log。本文の3回は egui.reset なし。チャットの3回は変換開始時（pass 1672、2583、2720）に毎回 egui.reset gained=true。本文がフォーカスを取り戻すため、チャットが再取得した際に egui が変換範囲を解除する。最初の1文字が選択から外れ、次の Preedit(1) の選択両端は (2,1)、(6,5)、(9,8)。確定開始位置は1、5、8となり、確定7文字に先頭各1文字が残って計10文字となった。

本文・チャット計6回すべて accepted=true。チャットの pass 1783、2704、2809 は確定時と続く5描画の計18件で chat.end の一致判定が真。確定文字の消失はこの範囲で再現せず。本文に戻った後の Text はペイン表示中6件、閉じた後6件とも os=no-context。閉じた後の pass 4265 では open も観測した。
## IME-LOG-002 診断版と画面の照合（2026-12-31 16:00）

target/ime-trace-20261231-155813-882.log と利用者の画面「n日本語k漢字」を照合。英字の種類は画面で確認した。通常の Text イベントはなく、2回とも Enabled,Preedit(1) で開始。pass 735、1769 でチャットがフォーカスを再取得し egui.reset が発生した。次の変換範囲は文字位置 1..2、5..6 で、先頭の n、k が置換対象から外れた。pass 1273、2353 の確定開始位置はそれぞれ1、5で accepted=true、commit_match=Some(true)。確定後は4文字、7文字。今回の症状は変換開始時のフォーカス競合による英字の残留。漢字の消失は報告されていない。
