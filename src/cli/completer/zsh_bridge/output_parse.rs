use super::super::provider::Candidate;

/// `capture.zsh` の `zpty -w z "$*"$'\t'`（132行目、vendor 元のまま・
/// 改変不可）は argv をスペースで単純結合して内側 zsh の PTY バッファへ
/// 流し込む。そのため `ctx.spans()` の各要素（`git commit -m "hello world"`
/// の `"hello world"` のような、空白を含む 1 span）をそのまま argv として
/// 渡すと、内側 zsh 側では単純な空白区切りで 2 単語に分裂してしまい、
/// `$CURRENT`（内側 zsh から見たカーソル位置の単語インデックス）が
/// ずれて誤った/空の補完しか返らなくなる（実機検証済み: 5 spans のはずが
/// 内側 zsh では 6 words と数えられる）。
///
/// これを `capture.zsh` 側を一切変更せずに解決するため、Rust 側で各 span を
/// **zsh のバックスラッシュエスケープ規則で事前にエスケープしてから**
/// スペース結合する。空白・タブ・zsh の特殊文字をエスケープしておけば、
/// `"$*"` によるスペース結合後も内側 zsh のレキサがそれぞれを 1 単語として
/// 正しく再構成できる。
///
/// 注意: これは *送信方向*（Rust argv → 内側 zsh の `"$*"` バッファ）専用の
/// エスケープテーブルであり、*受信方向*（compadd 候補行 → Rust 側の表示値）
/// の [`unquote_backslashes`] とは独立している。両者はテーブルがほぼ重なる
/// が完全一致ではない（`=` は送信方向のみ）— 用途が異なるため往復対称性は
/// 意図的に要求しない（詳細は [`ZSH_SPECIAL_CHARS`] のドキュメント参照）。
///
/// 末尾の partial span（trailing space による新規単語補完のマーカーとして
/// 意図的に空文字列のまま渡される — `context.rs` の `spans()` 参照）は
/// **空のまま**（エスケープ不要かつ変形禁止）とする。空文字列をエスケープ
/// すると空文字列のままなので実質的には no-op だが、意図を明示するため
/// 明示的にスキップする分岐を設けている。
///
/// span に制御文字（`\n` `\r` `\0` などの C0 制御文字）が含まれる場合は
/// `None` を返し、呼び出し元（`provide()`）はこのプロバイダを丸ごと諦めて
/// `None` に縮退する。PTY への1行バッファ経由という `capture.zsh` の
/// プロトコル上、制御文字を安全に表現する手段がなく、無理にエスケープ
/// すると `capture.zsh` 内部のセンチネル行判定（NUL 行 = 応答区切り）を
/// 壊しうるため、安全側に倒して補完を諦める。
pub(crate) fn escape_spans(spans: &[String]) -> Option<Vec<String>> {
    spans.iter().map(|span| zsh_escape_span(span)).collect()
}

/// zsh の特殊文字集合（バックスラッシュエスケープ対象）。
///
/// 空白・タブに加え、`unquote_backslashes` の unquote テーブルに含まれる
/// 特殊文字全て（`\` `"` `'` `` ` `` `$` `|` `&` `;` `<` `>` `(` `)` `{` `}`
/// `[` `]` `*` `?` `~` `#` `=`）を対象にする。`=` は unquote テーブルには
/// 無いが、zsh のファイル名展開（`=command` 形式）を無効化するため追加で
/// エスケープする（余分なエスケープは `unquote_backslashes` 側で単に
/// そのまま復元されるだけなので副作用がない）。
pub(crate) const ZSH_SPECIAL_CHARS: &[char] = &[
    ' ', '\t', '\\', '"', '\'', '`', '$', '|', '&', ';', '<', '>', '(', ')', '{', '}', '[', ']',
    '*', '?', '~', '#', '=',
];

/// 1つの span を zsh のバックスラッシュエスケープ規則でエスケープする。
///
/// 空文字列（trailing partial のマーカー）はそのまま返す（no-op、意図的に
/// 変形しない — [`escape_spans`] のドキュメント参照）。制御文字（C0:
/// U+0000〜U+001F、および DEL の U+007F。`char::is_control` はこの範囲を
/// 過不足なく判定する）を含む場合は `None` — ただしタブ（U+0009）だけは
/// 例外で、`ZSH_SPECIAL_CHARS` に含まれるエスケープ対象文字として扱う
/// （1行バッファに安全に表現できない改行・復帰・NUL 等とは異なり、タブは
/// バックスラッシュエスケープすれば1行のまま安全に表現できるため）。
pub(crate) fn zsh_escape_span(span: &str) -> Option<String> {
    if span.is_empty() {
        return Some(String::new());
    }

    if span.chars().any(|c| c.is_control() && c != '\t') {
        return None;
    }

    let mut out = String::with_capacity(span.len());
    for (i, ch) in span.chars().enumerate() {
        // 先頭の `~` はエスケープしない（`provider.rs` の `escape_for_insert` と
        // 同じ規則）。`\~/` にすると内側 zsh がチルダ展開せず、カレント直下の
        // `~` という名前のディレクトリを探して候補ゼロになる（`ls ~/` で補完が
        // 出ない不具合の一因）。
        if i == 0 && ch == '~' {
            out.push(ch);
            continue;
        }
        if ZSH_SPECIAL_CHARS.contains(&ch) {
            out.push('\\');
        }
        out.push(ch);
    }
    Some(out)
}

/// `capture.zsh` の stdout をパースして候補列に変換する。
///
/// PTY 由来の `\r\n` で分割し、末尾の空要素（トレイリング改行）は捨てる。
/// 各行は ANSI 除去 → バックスラッシュ unquote → 最初の `" -- "` で
/// value/description に分割、の順で処理する。
///
/// `pub(super)` なのは [`super::zsh_daemon::ZshDaemon`] が
/// 温存デーモンから読み取った候補行ブロック（NUL センチネル間、
/// `assets/zsh/daemon_init.zsh` の `compadd` オーバーライドが
/// `assets/zsh/capture.zsh` と同一の "value -- description" 形式で出力する）
/// をパースするために再利用するため。パースロジックの重複を避ける
/// （タスク指示: "Response parsing MUST reuse the existing zsh_bridge
/// parsing helpers"）。
pub(crate) fn parse_capture_output(stdout: &str) -> Vec<Candidate> {
    let mut lines: Vec<&str> = stdout.split("\r\n").collect();
    // 末尾の空要素（トレイリング区切りの結果）を捨てる。
    if lines.last() == Some(&"") {
        lines.pop();
    }

    lines
        .into_iter()
        .filter(|line| !line.is_empty())
        .filter_map(parse_capture_line)
        .collect()
}

/// 1 行を [`Candidate`] へ変換する。空行や value が空の行は `None`。
///
/// value/description の分割と value 末尾の空白除去は、エスケープ情報が
/// 残っている unquote **前**の文字列で行う（`\ ` で終わる値の空白は値の一部、
/// エスケープされていない末尾空白は `compadd -S ' '` 由来の接尾辞）。
pub(crate) fn parse_capture_line(line: &str) -> Option<Candidate> {
    let stripped = strip_ansi(line);

    let (raw_value, raw_description) = match stripped.find(" -- ") {
        // rest は " -- ..." なので " -- " (4 バイト) を飛ばす。
        Some(idx) => (&stripped[..idx], Some(&stripped[idx + 4..])),
        None => (stripped.as_str(), None),
    };

    let (raw_value, had_space_suffix) = trim_unescaped_trailing_spaces(raw_value);
    let value = unquote_backslashes(raw_value);
    let description = raw_description.map(unquote_backslashes);

    if value.is_empty() {
        return None;
    }

    // 接尾辞として空白が付いていた候補は「確定後に空白を入れる」意味なので
    // value からは除き、append_whitespace で表現する。
    let append_whitespace = had_space_suffix || !ends_with_no_space_rune(&value);

    Some(Candidate {
        value,
        description,
        append_whitespace,
    })
}

/// エスケープされていない末尾の空白を取り除き、取り除いたかどうかを返す。
///
/// compadd オーバーライド（`assets/zsh/*.zsh`）は `compadd -S ' '` 等の接尾辞
/// （`$hsuf$asuf`）を候補にそのまま連結して出力するため、git のブランチ補完
/// などで `"branch "` のように末尾空白付きの値が届く。そのまま挿入すると
/// 空白が二重になる上、候補値として不正確になるため除去する。直前の
/// バックスラッシュが奇数個の空白（`\ `）はファイル名等の一部なので残す。
pub(crate) fn trim_unescaped_trailing_spaces(raw: &str) -> (&str, bool) {
    let mut end = raw.len();
    while raw[..end].ends_with(' ') {
        let backslashes = raw[..end - 1]
            .bytes()
            .rev()
            .take_while(|&b| b == b'\\')
            .count();
        if backslashes % 2 == 1 {
            break;
        }
        end -= 1;
    }
    (&raw[..end], end != raw.len())
}

/// carapace 慣習の「この文字で終わる値の後ろにはスペースを入れない」文字集合
/// （`carapace-bridge` の `NoSpace([]rune("/=@:.,"))` と同じ）。
pub(crate) fn ends_with_no_space_rune(value: &str) -> bool {
    matches!(
        value.chars().last(),
        Some('/' | '=' | '@' | ':' | '.' | ',')
    )
}

/// ANSI エスケープシーケンス（CSI: `ESC [ ... <final byte>`）を取り除く。
///
/// compsys の候補行は色付け（`zstyle ':completion:*' list-colors` 等）で
/// ANSI コードが混じることがあるため、確定挿入前に必ず取り除く。
pub(crate) fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next(); // consume '['
                          // パラメータ・中間バイトを読み飛ばし、final byte (0x40-0x7E) で終端。
            for c in chars.by_ref() {
                if ('\u{40}'..='\u{7e}').contains(&c) {
                    break;
                }
            }
            continue;
        }
        out.push(ch);
    }
    out
}

/// `zsh.go` の unquoter テーブルと同じバックスラッシュエスケープを解除する。
///
/// 対象: `\\` `\&` `\<` `\>` `` \` `` `\'` `\"` `\{` `\}` `\$` `\#` `\|` `\?`
/// `\(` `\)` `\;` `\ ` `\[` `\]` `\*` `\~`
pub(crate) fn unquote_backslashes(input: &str) -> String {
    const ESCAPABLE: &[char] = &[
        '\\', '&', '<', '>', '`', '\'', '"', '{', '}', '$', '#', '|', '?', '(', ')', ';', ' ', '[',
        ']', '*', '~',
    ];

    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(&next) = chars.peek() {
                if ESCAPABLE.contains(&next) {
                    out.push(next);
                    chars.next();
                    continue;
                }
            }
        }
        out.push(ch);
    }
    out
}
