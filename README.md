# OpenViVi

Rust と eframe/egui で開発する、ViVi風のマルチタブGUIテキストエディタです。WindowsとUbuntuのネイティブ動作を基本仕様としています。機能の対応範囲と確認状況は [未実装項目一覧](docs/unimplemented.md)、仕様書の構成は [仕様書ガイド](spec/README.md) を参照してください。

## 起動

Rust安定版とGUI環境を用意し、プロジェクト直下で実行します。LinuxのGUI環境またはWSLgを使用します。

```sh
cargo run
# ファイルを指定する場合
cargo run -- README.md
```

## 終了

「ファイル → 終了」またはウィンドウの閉じるボタンで終了します。未保存の変更がある場合は破棄確認が表示されるため、必要な内容を先に保存してください。「キャンセル」で編集へ戻れます。

## ドキュメント

- [操作ガイド](docs/usage.md)
- [未実装・部分対応・検証待ちの一覧](docs/unimplemented.md)
- [ドキュメント案内](docs/README.md)
- [仕様書ガイド](spec/README.md)
- [開発ガイド](AGENTS.md)
