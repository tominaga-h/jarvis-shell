# Release

jarvish のリリース手順（開発者向け）。

## Flow

1. `develop` → `main` をマージし、`main` 上で Release コミット（`Cargo.toml` のバージョン更新・`docs/CHANGELOG.md`）を作る。
2. `main` を push し、**CI が緑になるのを待つ**。
3. `main` でタグを打って push する。タグ push で `.github/workflows/release.yml` が走り、バイナリ付きのドラフト GitHub Release が作られる。
   - `gh release create` は使わない。
4. リリースノートを `docs/release/<tag>.md` に書いてコミットし、ドラフトを公開する:
   ```bash
   gh release edit <tag> --notes-file docs/release/<tag>.md --draft=false --latest
   ```
5. `main` を `develop` にマージして push する。
6. 手動ステップ（実行前にユーザーへ確認する）:
   - `cargo publish`
   - Homebrew formula（`~/lab/homebrew-tap`）の version / sha256 を更新して push

## CI pitfalls

- CI は Linux で、ローカル macOS より新しい stable Rust を使う。
  - `#[cfg(target_os = "macos")]` でしか使わない item は Linux で dead code になり、`-D warnings` で落ちる。
  - 新しい clippy lint が発火することがある。
- ローカルで Linux 向けクロスチェックはできない（openssl）。タグを打つ前に必ず `main` の CI を確認する。
