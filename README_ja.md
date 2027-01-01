# cfsolve

[English](README.md) | **日本語** | [AGENTS.md](AGENTS.md)

**ブラウザを使わない、リクエストベースの Cloudflare Turnstile / IUAM（Managed Challenge）ソルバー（Rust）**

cfsolve は V8 サンドボックスの中で本物の Cloudflare チャレンジスクリプトを実行し、合成したブラウザ環境
（DOM / BOM / Canvas / WebGL / WebGPU / フォント / Intl / UA-CH など）を与えたうえで、HTTP リクエストは
Rust 側（Chrome と同じ TLS フィンガープリント、BoringSSL）から直接送ります。Chrome や Playwright などの
ブラウザプロセスを一切起動せずに、Turnstile ウィジェットのトークン（または Managed Challenge の
`cf_clearance` Cookie）を取得します。

- **ブラウザ不要。** 1 ソルブにつき 1 つの V8 isolate と、Rust の HTTP トランスポートだけ。
- **本物のチャレンジスクリプトを実行。** `api.js` と `h/g` オーケストレーターをそのまま動かし、
  ソルバーはそれらがプローブするブラウザ API を提供します。
- **Turnstile ウィジェット対応。** ページモード（`--turnstile`）と sitekey モード（`--sitekey`）、
  必要なら `--action` / `--cdata` も指定可能。
- **IUAM / Managed Challenge ページ対応。** Managed Challenge（Proof of Work を含む）を解いて `cf_clearance` を返します。
- **CLI と Rust ライブラリ。** コマンドラインは `cf-solve`、クレートとしては `cfsolve`。

`https://dashboard.nonecap.com/signup`（sitekey `0x4AAAAAADkESu5VN02iaX-3`、api.js build
`17ee31ac63b7`、`h/g` ルート）で検証済み：1 回あたり約 3〜9 秒で、本物の Turnstile トークン（2026-12-29 のチャレンジビルドで macOS arm64 は 880 文字、Linux は 858 文字）が発行されます。

### 動作確認済みサイト

| サイト | モード | 結果 |
| --- | --- | --- |
| `https://dashboard.nonecap.com/signup` | ページ / sitekey | トークン（858〜880 文字）、約 3〜9 秒 |
| `https://capskip.com/captcha-demo/cloudflare-turnstile/` | ページ / sitekey | トークン（858〜880 文字）、約 8 秒 |
| `https://nopecha.com/demo/turnstile` | ページ | トークン（21 文字のテストトークン）、約 4 秒 |
| `https://2captcha.com/demo/cloudflare-turnstile` | sitekey | トークン（21 文字のテストトークン）、約 3 秒 |
| `https://tools.ozeu.net/`（IUAM） | チャレンジページ | HTTP 200 + `cf_clearance`、約 8 秒 |
| `https://capskip.com/captcha-demo/cloudflare-challenge/`（IUAM） | チャレンジページ | HTTP 200 + `cf_clearance`、約 10 秒 |

ページモードはサイト自身のスクリプトがウィジェットを描画する必要があります。サイトの JavaScript が
サンドボックス内で失敗する場合（モジュール専用スクリプトなど）は、ウィジェットの sitekey を
`--sitekey` に渡してください。

## ビルド

必要なもの：Rust stable（edition 2024）、CMake、C/C++ コンパイラ、libclang、Linux/Windows では NASM
（BoringSSL 用）。`v8` クレートが初回ビルド時に V8 を取得・ビルドします。

```sh
cargo build --release --bin cf-solve
./target/release/cf-solve https://dashboard.nonecap.com/signup --turnstile --wait 40
```

リリースビルドは fat LTO のため、初回は数分、差分ビルドは 1〜2 分です。

## ランダム UA プロファイル

同梱の `profiles/mac` は記録済みの Chrome 159 プロファイルです。ランダムなデスクトップ Chrome 159 の
ユーザーエージェントと、対応する `profile.json` / `user-agent-data.json` / `navigator.json` を生成できます：

```sh
bun install
bun scripts/gen-profile.ts --platform win --out profiles/win
bun scripts/gen-profile.ts --platform linux --out profiles/linux
bun scripts/gen-profile.ts                 # ランダムなプラットフォーム → profiles/generated/<platform>
```

`user-agents` は生成時のみ使用します。実行ごとに `profiles/mac` の全ファイルをコピーし、プラットフォームに
見えるフィールド（UA / UA-CH、`navigator.platform`、ハードウェア、スクリーン / ウィンドウ、GPU / WebGL の
識別情報、音声、ウィンドウ位置）を上書きします。合成できない詳細な記録（フォント、canvas、audio、WebRTC、
shape データ）は記録済み Mac プロファイルのままです。同梱の `profiles/win` と `profiles/linux` はこの方法で
生成したものです。生成したディレクトリは `cf-solve --machine profiles/win` で使います。

`profiles/mac`、`profiles/linux`、`profiles/win` は Turnstile と IUAM の両方で使えます。`profiles/win` は
ハイブリッドな回避策です。`navigator.platform: Win32`、Windows UA-CH、NVIDIA WebGPU の識別情報、
Microsoft の音声は残しつつ、記録済みの macOS UA と Apple Metal WebGL 文字列を使い、canvas/フォントの
詳細記録も macOS のままです。以前の Windows UA プロファイルは対話型チャレンジ後に `600010` で拒否されました。
実 Windows Chrome のキャプチャは Turnstile を通過しますが、レビュー検証で canvas/WebGL/フォントを Windows の
値に合わせてもなお失敗し、残った決定的な差異は DOM レイアウトプローブでした。このハイブリッドが通るのは、
macOS UA・Apple WebGL・Mac の canvas/フォントが互いに整合しているためです。生成器も `--platform win` で
同じハイブリッドを生成します。

## クイックスタート

```sh
# 1) ページモード：実ページを読み込んで解く（Next.js のハイドレーションまで実行）
cf-solve https://dashboard.nonecap.com/signup --turnstile --wait 40

# 2) sitekey モード：指定 URL で 1 ウィジェットだけのページを合成して解く
cf-solve https://dashboard.nonecap.com/signup --turnstile --sitekey 0x4AAAAAADkESu5VN02iaX-3 --wait 40
```

- トークンは **stdout** に 1 行、進捗とサマリは **stderr** に出ます。
- 終了コード `0` でトークン取得成功。
- `--json` を付けると結果全体を 1 行の JSON で出力します：

```json
{"cleared": true, "status": 200, "verdict": "passed", "elapsed_ms": 2875,
 "turnstile": "1.KVQZV27v39dIGVgMl7cqaGXlHFBKDewnbj_ifJ...", "exit": {"address": "203.0.113.10", "colo": "FRA", "country": "DE"}}
```

- `CF_LOG=1` でタイムライン（リクエスト、postMessage、JS の実行時間など）を stderr に出力します。

### CLI フラグ

| フラグ | 説明 |
| --- | --- |
| `--turnstile` | ページの Turnstile トークンを本文の代わりに出力 |
| `--sitekey <key>` | ページを読み込まず、この sitekey のウィジェットを組み立てて解く |
| `--action <name>` / `--cdata <value>` | ウィジェットの action / cdata（`--sitekey` と併用） |
| `--wait <seconds>` | 制限時間（既定 20 秒） |
| `--proxy <url>` | `http://` または `socks5h://` |
| `--secondary-proxy <url>` | オーケストレータースクリプトだけ別プロキシ経由にする |
| `--tunnel` | `--proxy socks5h://127.0.0.1:1080` の短縮形 |
| `--country <code>` | タイムゾーンを国コードから設定 |
| `--detect-country` | 出口の国を調べてからタイムゾーンを設定 |
| `--seed <number>` | マシン状態と identity を固定 |
| `--synthetic` | seed から新しい identity を合成 |
| `--unsafe-gpu` | 合成 identity に別の Apple GPU クラスを許可 |
| `--machine <dir>` | 組み込みの `profiles/mac` 以外のマシンプロファイルを読み込む |
| `--clearance` | 本文の代わりに再利用するリクエストヘッダを出力 |
| `--clearance-only` | `cf_clearance` がセットされた時点で止める |
| `--json` | 結果全体を 1 つの JSON オブジェクトで出力 |
| `--minimal` | ステータス行だけ出力 |
| `--refresh <n>` | 解いた後にチャレンジスクリプトを n 回再実行 |
| `--rounds <n>` | 1 回の呼び出しで解くチャレンジ数（既定 3） |
| `--v8-flags <flags>` | `src/solve.rs` の既定値の後に V8 へ渡すフラグ |
| `--repeat <n>` `--concurrency <n>` | 負荷テストモード（seed ごとに 1 ソルブ、集計を出力） |

### IUAM / Managed Challenge ページ

「I'm Under Attack Mode」や Managed Challenge のページは、`--turnstile` を付けずにページ URL を渡します。
ソルバーはチャレンジページのオーケストレーター（`/cdn-cgi/challenge-platform/h/g/orchestrate/chl_page/v1`）を実行し、
Proof of Work と埋め込み Turnstile ウィジェットを解いて `cf_clearance` を取得したうえで、ページを再取得して
クリア後の本文を出力します：

```sh
cf-solve https://tools.ozeu.net/ --wait 40            # クリア後のページ本文（HTTP 200）
cf-solve https://tools.ozeu.net/ --wait 40 --json     # {"cleared": true, "verdict": "passed", "cookies": [{"name": "cf_clearance", ...}], ...}
cf-solve https://tools.ozeu.net/ --wait 40 --clearance  # 再利用するリクエストヘッダ（Cookie 込み）を出力
cf-solve https://tools.ozeu.net/ --wait 40 --clearance-only  # cf_clearance がセットされた時点で止める
```

`cf_clearance` は出口 IP と User-Agent に紐づくので、後続リクエストには `--clearance` のヘッダ（または同じ
`--proxy` とプロファイル）を使ってください。

## 並列サーバー（cf-server）

`cf-server` は V8 エンジンを HTTP でラップした並列ソルブサーバーです。詳細な API・独立性・
デプロイの注意は [docs/parallel-server.md](docs/parallel-server.md) を参照してください。

```sh
cargo build --release --bin cf-server
CF_LISTEN=127.0.0.1:8080 CF_CONCURRENCY=4 ./target/release/cf-server
```

各ソルブは独自のスレッド・V8 isolate・Cookie jar・identity を持ち、`CF_CONCURRENCY` が同時ソルブ数を
制限します（既定は CPU 並列度）。

エンドポイント：

- `GET /health` → `{ "ok": true, "solver": "cfsolve-v8" }`
- `POST /solve` — `{ "url": "https://...", "wait": 40, "clearance_only": true }`
  （ウィジェットは `"turnstile": true`、または `"sitekey": "0x..."` + 任意で `action` / `cdata`）

レスポンスには `cookies` / `cookie_header` / `headers` / `user_agent` / `elapsed_ms` / `exit`
（ウィジェットは `turnstile`）が含まれます。各 Cookie には `path` / `secure` / `httpOnly`（任意で
`domain` / `sameSite`）も含まれるので、wreq-js ではソルブごとに新しいセッションを作り
`session.setCookies(cookies, origin)` で復元してください。後続リクエストには Cookie 以外の同じヘッダと
同じ出口 IP を使ってください。詳細は [docs/parallel-server.md](docs/parallel-server.md#using-the-cookie-with-wreq-js) を参照。

## 仕組み

1. `api.js` を取得して V8 isolate 内で実行。チャレンジ iframe
   （`/cdn-cgi/challenge-platform/h/g/turnstile/f/av0/rch/<widget>/<sitekey>/auto`）を
   同じ isolate 内の 2 つ目の realm として動かします。
2. オーケストレータースクリプトは環境（DOM、canvas、WebGL、WebGPU、フォント、Intl、UA-CH、
   WebRTC、audio、worker など）をプローブし、ペイロードを暗号化して送ります。ソルバーはそれらの
   ブラウザ API を `src/impls/` に実装し、記録済みの macOS Chrome プロファイル（`profiles/mac`）を
   使います。
3. Turnstile の流れ：`fo1`（約 1.9 KB）→ 約 200 KB のレスポンス → `fo2`（約 70 KB）→
   `interactiveBegin`（チェックボックス表示）→ ソルバーがクリック（`src/impls/interact.rs`）→
   `fo3`（約 73 KB）→ `complete` メッセージ → `postMessage` からトークンを取り出す
   （`src/impls/trace.rs`）。
4. スクリプトが行う `fetch` / `XHR` / WebSocket / WebRTC はすべて Rust のトランスポート
   （`src/transport.rs`、`src/http.rs`）に橋渡しされ、Chrome の TLS フィンガープリントとヘッダ順で送られます。
5. Managed Challenge ページでも同じ仕組みでオーケストレーター（Proof of Work を含む）を実行し、
   `cf_clearance` を回収します。

## Rust ライブラリ

```toml
[dependencies]
cfsolve = { path = "../cfsolve" }
```

```rust
use cfsolve::{Options, TurnstileWidget};

let outcome = cfsolve::solve(&Options::new("https://dashboard.nonecap.com/signup").with_turnstile())?;
let token = outcome.turnstile.expect("token");

let widget = TurnstileWidget::new("0x4AAAAAADkESu5VN02iaX-3");
let outcome = cfsolve::solve(&Options::new("https://dashboard.nonecap.com/signup").with_turnstile_widget(widget))?;
```

各ソルブは独自のスレッド・V8 isolate・Cookie jar・seed・identity・出口を持ち、共有されるのは
ネットワークランタイムだけです。`cfsolve::solve_many(jobs, concurrency)` でバッチ実行できます。

クレートに含まれる他のバイナリ：

- `cf-sites` — `tests/sites.txt`（`url | status | body marker`）の全行を解いて検証。
- `cf-request` — stdin の JSON で記述した 1 リクエストをソルバーの TLS スタックで送信。
- `cf-fetch <url>` — JavaScript を実行せずにリダイレクトを追い、ヘッダと Cookie を表示。

## デバッグ・解析

実ブラウザとペイロードを比較するためのフックが組み込まれています：

```sh
# /fo/ のリクエスト/レスポンス本文とセッションキーを保存
CF_LOG=1 CF_DUMP_FO=/tmp/fo CF_DUMP_KEYS=/tmp/keys \
  cf-solve https://dashboard.nonecap.com/signup --turnstile --sitekey 0x4AAAAAADkESu5VN02iaX-3 --wait 40

# ダンプしたペイロードを復号（s16 はチャレンジビルドごとに固定）
python3 tools/fo_decrypt.py /tmp/fo/fo-10-req.bin /tmp/keys/key-0-iframe.bin \
  64584341535a5447656f4f7272465351 /tmp/fo3.pt.bin

# 復号済みペイロード 2 つを文字列として差分比較
python3 tools/fo_diff.py /tmp/fo3.pt.bin.json /tmp/chrome-fo3.pt.bin.json
```

`tools/cdp-capture.py` は実 Chrome（blowser 経由）から同じ成果物（128 バイトのセッションキー、
`/fo/` のリクエスト/レスポンスとリクエストヘッダ `fo-N-headers.json`、ray id、最終トークン）を
オラクルとして採取します。`CF_DUMP_SCRIPTS=<dir>` でチャレンジスクリプトを保存でき、
`CF_LOG_HEADERS=1` でソルバーの送信ヘッダを表示して比較できます。

Cloudflare がチャレンジを変更したとき（新ビルド、`fail 600010`、`fo2` で 400、未実装の DOM API など）の
手順は [AGENTS.md](AGENTS.md) に詳しく書いてあります。

## 制限事項

- Turnstile トークンは単回使用です。ページ側のコールバック（フォーム送信）はソルバー内では実行されません。
- Cloudflare は頻繁にチャレンジを変更します。変更された場合は環境またはトランスポートを更新してください
  （差分の見つけ方は AGENTS.md）。
- 同梱のブラウザプロファイルは 1 つ（`profiles/mac`、macOS の Chrome 159）です。他のプラットフォームは
  別途記録が必要です（`--machine`）。
- ソルブごとのタイムゾーン指定は Linux のみ対応です。macOS/Windows では最初のソルブがプロセスの
  タイムゾーンを設定します。
- 短時間に連続実行すると `400020` や `600010` が返ることがあります。レート制限に注意してください。

## クレジット・ライセンス

MIT — [LICENSE](LICENSE) を参照。

cfsolve は [proofofbots/cloudflare-challenge-solver](https://github.com/proofofbots/cloudflare-challenge-solver)
（MIT）をベースにしています。V8 サンドボックス、ブラウザ環境、トランスポートは同プロジェクトによるものです。
このプロジェクトでの追加分は、`MessageChannel`/`MessagePort` と `IntersectionObserver`/`ResizeObserver`
（Next.js などの実ページで必要）、`CF_DUMP_FO` / `CF_DUMP_KEYS` の解析フック、`tools/` の各ツールです。
