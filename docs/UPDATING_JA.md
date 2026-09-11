# アップデート

Jarvish を最新バージョンに更新する方法です。

> [Jarvish](README_JA.md) ドキュメントの一部です。

## 🔄 アップデート

Jarvish にはビルトインの `update` コマンドがあり、最新バージョンへの自己更新が可能です。

```bash
update            # GitHub Releases から最新バージョンに更新
update --check    # 新しいバージョンがあるか確認（インストールはしない）
```

Homebrew でインストールされている場合は自動検知し、`brew upgrade jarvish` の使用を案内します。

### ローカルバイナリからのアップデート

ソースからビルドする開発者向けに、ローカルのビルド済みバイナリからの更新もサポートしています：

```bash
update --local                    # デフォルトパス（target/release/jarvish）を使用
update --local /path/to/jarvish   # カスタムパスのバイナリを使用
update --check --local            # ローカルバイナリのバージョンを確認（インストールはしない）
```

更新が成功すると、jarvish は新しいバージョンを適用するために自動的に再起動します。
