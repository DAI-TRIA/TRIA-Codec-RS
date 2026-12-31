<div align="center">

# TRIA-Codec-RS

### One 682 KB binary. FLAC and MP3, both directions.
### FLACもMP3も、682KBのバイナリ1つで。

Encode, decode, convert FLAC straight to MP3, or preview a FLAC file<br>
through MP3 without writing an MP3 file. Zero external Rust crates.

エンコードもデコードも、直接変換も、MP3経由プレビューも。<br>
外部Rustクレート0。標準形式のまま、内部判断だけ三値制御。

| 682,376 B | 5 / 6 | 67.4× | 7.6× |
|:---:|:---:|:---:|:---:|
| binary size<br>バイナリサイズ | tests with higher SNR than LAME*<br>LAMEより高SNRの条件* | FLAC encode<br>FLACエンコード | MP3 192k encode<br>MP3エンコード |

</div>

## What it does / できること

| | |
|---|---|
| **FLAC encode / decode** | Lossless, exact PCM restoration in tested cases / 可逆。試験条件でPCM完全一致 |
| **MP3 encode / decode** | MPEG-1 Layer III、CBR 128/192/320 kbps |
| **Direct FLAC → MP3** | Folder batch, tags and cover art carried over / フォルダ一括変換、タグ・カバー画像引継ぎ |
| **Play FLAC through MP3** | `stream-pcm --via-mp3` — MP3-preview PCM, no MP3 file written / MP3ファイルを作らずプレビューPCMを出力 |
| **Resampling / リサンプル** | Band-limited sinc / 帯域制限sinc |
| **Raw PCM output** | Headerless s16le/s24le, pipe-ready / ヘッダなし、プレイヤーへパイプ可能 |
| **Tagging / タグ付け** | Metadata and cover art / メタデータ・カバー画像 |

## Why it stands out / 何が凄いのか

**It locally beats the standard.** In an independent comparison against FFmpeg's default libmp3lame (same decoder, two artificial one-second signals), TRIA's MP3 encoder had higher waveform SNR in 5 of 6 nominal-bitrate tests — and lost the 320 kbps fixed-tone test (49.17 dB vs 77.19 dB). A local win, not a universal one; SNR is not a listening score.

**定番に、局所的に勝っている。** FFmpeg既定のlibmp3lameとの独立比較（同一デコーダー、人工1秒信号2種）で、公称ビットレート6条件中5条件、TRIAのMP3エンコーダーの波形SNRが上回りました。320 kbps固定複合音では敗北（49.17 dB対77.19 dB）。全面的な優位ではなく、局所的な勝利です。SNRは聴感評価でもありません。

![Waveform SNR vs LAME, five synthetic diagnostics at 128 kbps (historical developer report)](docs/figures/snr-animated.svg)

**Small.** Both codecs, both directions, tagging, resampling and direct conversion in 682,376 B, zero external Rust crates.

**小さい。** 両コーデック・双方向・タグ・リサンプル・直接変換込みで682,376 B、外部Rustクレート0。

**Fast.** Five-second 44.1 kHz stereo function benchmark (file I/O excluded): FLAC encode 67.4× realtime, MP3 192 kbps encode 7.6×; decode 349.8× / 161.3×.

**速い。** 5秒44.1 kHzステレオの関数ベンチ（ファイルI/O除く）で、FLACエンコード実時間の67.4倍、MP3 192 kbpsエンコード7.6倍。デコードは349.8倍／161.3倍。

## Quick start / すぐ試す

```sh
cargo build --release --offline --locked

./target/release/tria_codec encode-flac input.wav output.flac
./target/release/tria_codec decode-flac output.flac restored.wav
./target/release/tria_codec encode-mp3  input.wav output.mp3 192
./target/release/tria_codec decode-mp3  output.mp3 decoded.wav
./target/release/tria_codec flac-to-mp3 input.flac converted.mp3 192
./target/release/tria_codec stream-pcm  input.flac --via-mp3 128 --rate 48000 > preview.raw
```

The bundled Linux executable is `./bin/tria_codec`. Use a new output filename each time — the CLI can overwrite existing files. Details, validation conditions and limits follow below.

同梱のLinux実行ファイルは `./bin/tria_codec`。既存ファイルを上書きする可能性があるため、出力には新しいファイル名を指定してください。詳細・検証条件・限界は以下に続きます。

---

[English](#english) | [日本語](#日本語)

## Details

TRIA-Codec-RS is an independent Rust implementation of FLAC and MPEG-1 Layer III (MP3) encoding and decoding. The file formats stay standard-compatible; some internal encoding choices use TRIA's three-value controls: decrease, hold, or increase. The MP3 encoder combines a polyphase filterbank, transient block selection, adaptive stereo, multi-digit ternary bit allocation, and feedback around quantization. FLAC preserves exact PCM in the tested cases; MP3 is lossy.

Current build: **0.2.6 (CLI r1 + regenerated WLS window)**, Linux x86-64 executable 682,376 B, SHA-256 `59c4369a1f982f3cd699dc24d3d506f86540584fb36ea498759a558d274b661f`. Zero external Rust crates; the binary dynamically links Linux system libraries (`libc`, `libm`, `libgcc_s`). It is not a Windows or Android executable. Source builds with Cargo (tested with Rust 1.63.0): `cargo build --release --offline --locked`.

### Limits

- MP3: MPEG-1 Layer III CBR 128/192/320 kbps. VBR/ABR, MPEG-2/2.5 and various optional modes are not implemented.
- FLAC: 16/24-bit mono/stereo, including high sample rates up to 192 kHz in tested cases. Native 20-bit and WAVE_FORMAT_EXTENSIBLE input are unsupported.
- The CLI buffers whole files. It is not bounded-memory or incremental low-latency streaming; MP3 preview is whole-file processing with PCM pipe output, and gapless playback is not implemented.
- Folder conversion is nonrecursive and not transactional; same output names may collide. Use a new output filename each time — the CLI can overwrite existing files.
- Headerless PCM receivers need the exact channels/rate/sample format specified.
- Tests so far are finite and largely synthetic-signal based. They are not complete format certification, and rigorous double-blind listening evaluation is still pending.

### Documentation

- [Illustrated introduction (English, PDF)](docs/INTRO-EN.pdf) · [Markdown](docs/INTRO-EN.md)
- [Formal research paper (English, PDF)](docs/PAPER-EN.pdf) · [Markdown](docs/PAPER-EN.md)
- [図解紹介（日本語PDF）](docs/INTRO-JA.pdf) · [Markdown](docs/INTRO-JA.md)
- [正式論文（日本語PDF）](docs/PAPER-JA.pdf) · [Markdown](docs/PAPER-JA.md)
- [Evidence and methods](docs/EVIDENCE.md) · [Validation and limits](docs/CLI-026-R1-VALIDATION.md) · [Provenance](PROVENANCE.md) · [Source-provenance notice](SOURCE-NOTICE.md)

Version history, measurement conditions and earlier-build evidence live in the documents above, not in this README.

## 日本語

TRIA-Codec-RSはFLAC（可逆）とMPEG-1 Layer IIIのMP3（非可逆）をエンコード・デコードするRust製の独立コーデックです。ファイル形式は標準互換のまま、内部の一部判断にTRIAの三値制御「減らす・保持・増やす」を用います。MP3エンコーダーはポリフェーズフィルタバンク、過渡音ブロック切替、ステレオ適応、多桁三値ビット配分、量子化の閉路制御を組み合わせています。FLACは試験条件でPCM完全一致、MP3は非可逆です。

現在のビルドは **0.2.6（CLI r1＋WLS窓再生成版）**、Linux x86-64実行ファイル682,376 B、SHA-256 `59c4369a1f982f3cd699dc24d3d506f86540584fb36ea498759a558d274b661f`。外部Rustクレート0で、Linux共有ライブラリ（`libc`、`libm`、`libgcc_s`）に動的リンクします。Windows／Android用実行ファイルではありません。ソースはCargoでビルドできます（Rust 1.63.0で確認）: `cargo build --release --offline --locked`。

### 限界

- MP3: MPEG-1 Layer III、CBR 128/192/320 kbps。VBR/ABR、MPEG-2/2.5等、一部仕様は未対応。
- FLAC: 16/24-bit mono/stereo、試験条件で192 kHzまで。native 20bitとWAVE_FORMAT_EXTENSIBLE入力は未対応。
- CLIはファイル全体を保持します。固定RAM・逐次低遅延ストリーミングではなく、MP3プレビューも全ファイル処理後のPCMパイプ出力で、gapless再生は未対応。
- フォルダ変換は直下のみで、一括処理の途中失敗時に既出力が残る場合や同名衝突があります。既存ファイルを上書きする可能性があるため、出力には新しいファイル名を指定してください。
- ヘッダなしPCMの受け側にはrate/channel/sample formatの明示が必要です。
- 試験は有限で、人工信号中心です。完全な規格認証ではなく、厳密な二重盲検聴感評価も未実施です。

### 資料

- [図解紹介（日本語PDF）](docs/INTRO-JA.pdf) · [Markdown](docs/INTRO-JA.md)
- [正式論文（日本語PDF）](docs/PAPER-JA.pdf) · [Markdown](docs/PAPER-JA.md)
- [Illustrated introduction (English, PDF)](docs/INTRO-EN.pdf) · [Markdown](docs/INTRO-EN.md)
- [Formal research paper (English, PDF)](docs/PAPER-EN.pdf) · [Markdown](docs/PAPER-EN.md)
- [証拠と方法](docs/EVIDENCE.md) · [検証と制約](docs/CLI-026-R1-VALIDATION.md) · [出典](PROVENANCE.md) · [ソース由来表示](SOURCE-NOTICE.md)

版の履歴、測定条件、旧版の証拠は上の資料に置き、このREADMEには載せていません。

## Development / 開発について

I direct the research, define the constraints and make final decisions as DAI-TRIA. Development uses GPT, Gemini, MUSE and Dots extensively, including design, implementation, testing, independent internal checks, documentation and translation. Internal checks are not external peer review.

DAI-TRIAが研究の方向・制約・最終判断を担っています。GPT、Gemini、MUSE、Dotsを全面的に活用し、設計、実装、試験、独立内部確認、文書作成・翻訳を進めています。内部確認は外部査読ではありません。

Original author-controlled materials are offered under [Apache-2.0](LICENSE); third-party works, standards, tools and trademarks retain their respective terms. See [runtime notices](licenses/README.md), [source-provenance notice](SOURCE-NOTICE.md) and [provenance record](PROVENANCE.md). Support is entirely optional; nothing is required to use the source under its license.

自作分については権利を有する範囲で [Apache-2.0](LICENSE) を適用します。第三者の資料・規格・ツール・商標にはそれぞれの条件が適用されます。表示は [licenses/README.md](licenses/README.md)、[SOURCE-NOTICE.md](SOURCE-NOTICE.md)、[PROVENANCE.md](PROVENANCE.md) に記載。支援は完全に任意です。
