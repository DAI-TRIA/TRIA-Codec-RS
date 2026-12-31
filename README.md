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

## English

TRIA-Codec-RS is an independent Rust implementation of FLAC and MPEG-1 Layer III (MP3) encoding and decoding. The same standard-compatible file formats are retained, while some internal encoding choices use TRIA's three-value controls: decrease, hold, or increase. The project began as part of research into an audio toolbox for Android; this implementation is not an Android release, and its design is not inherently restricted to a particular CPU or device. This repository separates the codec from the wider TRIA system. The current build is **0.2.6 (CLI r1 + regenerated WLS window)**. It retains the direct conversion, PCM output, and CLI corrections while replacing the MP3 filterbank prototype with coefficients reproducible to a documented numerical tolerance. Cargo and the CLI version string remain 0.2.6; the executable SHA-256 distinguishes the new build.

> **Current revision:** [Regeneration and source provenance (English)](docs/PROVENANCE-REVISION-EN.md) · [日本語補遺](docs/PROVENANCE-REVISION-JA.md) · [Technical validation](docs/WLS-REGENERATION-VALIDATION.md) · [Generator](tools/generate_wls_window.py) · [Provenance and unresolved rights questions](PROVENANCE.md).
>
> The new Linux executable is 682,376 B, SHA-256 `59c4369a1f982f3cd699dc24d3d506f86540584fb36ea498759a558d274b661f`. The 256 regenerated coefficients differ from the old array; generator verification gives maximum absolute error 4.751e-15 against the new stored values (tolerance 1e-11, **not** bit identity). Built-in MP3 self-test SNR decreased slightly relative to old CLI r1. Do not attribute the earlier quality benchmarks to this revision. FLAC regression and MP3 cross-decoding were rerun; see the addendum for exact conditions. These finite tests are not complete format certification or redistribution-rights clearance.

### What is here

- The complete regenerated-WLS + CLI-r1 Cargo release executable compiled independently on x86-64 GNU/Linux is **682,376 bytes (666.38 KiB)**, +57,344 B versus the historical 0.2.4 build. It includes both codecs, both directions, tagging, sample-rate conversion, direct FLAC-to-MP3 conversion, and raw PCM output. External Rust crates: zero; it still depends on Linux system shared libraries.
- Historical 0.2.4 independent minimum-purpose measurement wrappers were **444,808 B for MP3 encoding** and **379,272 B for FLAC encoding**. These are research size measurements, not separately distributed executables. The MP3 and FLAC encoder implementation source files are 85,541 B and 25,794 B respectively, excluding shared code.
- Historical 0.2.4 independent recompilation: 24/24 FLAC cross-decode directions restored PCM exactly (32/44.1/48 kHz, 16/24-bit, mono/stereo); 36/36 MP3 cross-decode directions ran successfully (three sample rates, 128/192/320 kbps CBR, mono/stereo). These are finite nonmusical signal tests, not complete format certification.
- **Historical 0.2.4 CLI r1 high-resolution FLAC verification:** 44.1/48/88.2/96/176.4/192 kHz, 16/24-bit mono/stereo, 24 conditions × three independent PCM comparisons = 72/72 exact. Native 20-bit FLAC and 20-bit/WAVE_FORMAT_EXTENSIBLE input are unsupported; 20 significant bits inside ordinary 24-bit PCM remain 24-bit storage. [High-resolution validation](docs/CLI-R1-VALIDATION.md#high-resolution-flac-extension-check--ハイレゾ対応範囲の実証追補).

The MP3 encoder uses a revised polyphase filter window, transient block selection, adaptive stereo, multi-digit ternary bit allocation, and feedback around quantization. This is an implementation of ordinary MP3 files, not a new file format. The FLAC path preserves exact PCM in the tested cases; MP3 is lossy.

### Latest changes and tested limits

- 0.2.5/0.2.6 add direct FLAC-to-MP3 conversion (including immediate-folder batch conversion and supported metadata/cover), sample-rate conversion with a band-limited sinc, and headerless s16le/s24le PCM output. The **historical** 0.2.6 CLI r1 corrected help/version and FLAC vendor metadata only; the subsequent regenerated WLS revision changes the MP3 numerical path.
- Historical CLI-r1 retest (before WLS regeneration), 192 kHz stereo24, one-second artificial PCM: WAV 1,152,044 B, tagged FLAC 741,361 B; native FLAC PCM exact in all three internal/external directions. Untagged FLAC old/new entire file identical, tagged FLAC differs only in vendor, MP3 old/new byte-identical at 128/192/320 kbps. Five raw formats also matched between builds and traversed FFmpeg exactly. Downsampling or MP3 transcoding does not preserve original PCM.
- Direct 48 kHz gives 48,000 frames (24-bit 288,000 B / 16-bit 192,000 B). MP3 preview gives 50,155 frames (1.0449 s, gapless not implemented); its 24-bit output is expanded 16-bit, not restored high-resolution PCM. Native 20-bit input is unsupported. Physical DAC/Android not tested.
- The reported 103.97 dB uses a specific 192 kHz 1 kHz+48 kHz synthetic signal and pure 1 kHz reference after conversion to 44.1 kHz; it is neither full stopband rejection nor MP3 quality. The CLI uses whole-file buffers: independent **upstream 0.2.6** sampled memory lower bounds about 8 MiB at 1 second and 33 MiB at 5 seconds; first byte at about 0.525 s direct / 2.396 s via MP3 (5 s input). It is not bounded-memory or incremental low-latency streaming. [New validation and limits](docs/CLI-026-R1-VALIDATION.md).

### Historical comparison and limitations

In the independently measured 0.2.4 comparison against FFmpeg's default libmp3lame with the same decoder and two artificial one-second signals, TRIA had higher waveform SNR in **5 of 6** nominal-rate comparisons. The negative result matters: on the 320 kbps fixed-tone input, LAME scored 77.19 dB against TRIA's 49.17 dB. Delay was aligned, but gain was not normalized; nominal rates are matched, actual file lengths differ. This is not a general perceptual ranking. Historical one-listener A/B trials were mixed, and rigorous double-blind ABX is still pending. VBR/ABR encoding, MPEG-2/2.5 and various other optional MP3/FLAC modes are not implemented. The CLI currently buffers whole audio data, so executable size is not a working-memory limit.

![Measured binary and source sizes](docs/figures/size.png)

### Use it

The bundled executable, if on the supported Linux target, can be run directly. The source can also be built using Cargo (tested with Rust 1.63.0):

```sh
cargo build --release --offline --locked
./target/release/tria_codec --version
./target/release/tria_codec --help
./target/release/tria_codec self-test
./target/release/tria_codec encode-flac input.wav output.flac
./target/release/tria_codec decode-flac output.flac restored.wav
./target/release/tria_codec encode-mp3 input.wav output.mp3 192
./target/release/tria_codec decode-mp3 output.mp3 decoded.wav
./target/release/tria_codec flac-to-mp3 input.flac converted.mp3 192
./target/release/tria_codec flac-to-mp3 input_folder new_output_folder 128
./target/release/tria_codec decode-flac input.flac output48.wav --rate 48000
./target/release/tria_codec stream-pcm input.flac --rate 48000 --s24le > audio48.raw
./target/release/tria_codec stream-pcm input.flac --via-mp3 128 --rate 48000 > preview.raw
# If the source is stereo (external player, not part of the codec):
ffplay -f s24le -ar 48000 -ac 2 audio48.raw
```

For the prebuilt executable, replace `./target/release/tria_codec` with `./bin/tria_codec`. The binary is an x86-64 ELF PIE, dynamically linked to `libc.so.6`, `libm.so.6`, `libgcc_s.so.1` and the GNU/Linux dynamic loader. It is not a Windows or Android executable. **Use a new output filename each time:** the upstream CLI can overwrite existing files. Folder conversion is nonrecursive and not transactionally all-or-nothing; same output names may collide. Specify the exact channels/rate/sample format for the headerless PCM receiver. The upstream 0.2.6 lacked working standalone `--help` and `--version`, and used an old FLAC vendor string. CLI r1 corrects these; Cargo remains 0.2.6. Both flags print to stdout and exit 0. The historical CLI-r1-only regression matched original 0.2.6 audio data in the tested cases; the current regenerated-WLS MP3 output is different. FLAC and native/direct-resampled PCM regression results remain identical in the documented tests. `verify_codec.sh` additionally uses FFmpeg and Python for external validation, not codec execution.

### Historical research documents (before WLS regeneration)

- [Illustrated introduction (English, PDF)](docs/INTRO-EN.pdf) · [Markdown](docs/INTRO-EN.md)
- [Formal research paper (English, PDF)](docs/PAPER-EN.pdf) · [Markdown](docs/PAPER-EN.md)
- [Evidence and methods](docs/EVIDENCE.md) · [Independent build sizes](docs/independent-build-sizes.csv) · [New comparison measurements](docs/independent-quality-results.csv) · [Figure sources](docs/FIGURES.md)

## 日本語

TRIA-Codec-RSはFLAC（可逆）とMPEG-1 Layer IIIのMP3（非可逆）をエンコード・デコードするRust製の独立コーデックです。既存の標準ファイル形式は変えず、内部の一部判断へTRIAの三値制御「減らす・保持・増やす」を用います。当初はAndroidで使う音響ツールボックスの研究から始まりましたが、現時点の同梱物はLinux向けです。将来の設計は特定端末・CPU・規模に限定していません。本リポジトリはTRIA本体と分離したコーデックの配布候補です。現在は **0.2.6（CLI r1＋WLS窓再生成版）** です。直接変換・PCM出力・CLI修正を維持し、MP3フィルタバンクの窓係数を数値再現可能な形へ置き換えています。CargoとCLIの版表示は0.2.6のままで、実行ファイルSHA-256で区別します。

> **今回の更新:** [再生成・出典追補（日本語）](docs/PROVENANCE-REVISION-JA.md) · [English addendum](docs/PROVENANCE-REVISION-EN.md) · [技術検証](docs/WLS-REGENERATION-VALIDATION.md) · [生成器](tools/generate_wls_window.py) · [出典と未確認の権利関係](PROVENANCE.md)。
>
> 新Linux実行ファイルは682,376 B、SHA-256 `59c4369a1f982f3cd699dc24d3d506f86540584fb36ea498759a558d274b661f`。256係数は旧配列と異なり、新配列に対する生成器の最大絶対誤差は4.751e-15（許容差1e-11、**ビット完全一致ではない**）。MP3自己試験のSNRは旧CLI r1よりわずかに低下しています。旧版の品質測定結果を新版の実績として扱いません。FLAC回帰とMP3相互復号を再検証しており、条件は補遺参照。有限試験であり、完全な規格適合や再配布権限を保証しません。

### 実装・大きさ

- x86-64 GNU/Linuxで独立ビルドしたWLS再生成＋CLI r1のCargo release統合実行ファイルは **682,376 B（666.38 KiB）**、旧0.2.4から57,344 B増。両形式のエンコード／デコード、タグ、リサンプル、直接変換、RAW出力を含みます。外部Rustクレート0ですが、Linux共有ライブラリには依存します。
- 旧0.2.4の単用途容量測定用フロントエンドは **MP3エンコード444,808 B、FLACエンコード379,272 B**。これらは研究上の測定用で、個別配布実行ファイルではありません。MP3／FLACエンコーダーの実装ファイル実長は85,541 B／25,794 B、共通コード等は別です。
- 旧0.2.4独立再ビルドではFLACは32/44.1/48 kHz、16/24-bit、mono/stereoの24/24交差経路でPCM完全一致。MP3は3サンプルレート、CBR128/192/320 kbps、mono/stereoの36/36交差経路の復号成功。非楽曲の人工信号での限定試験で、完全規格認証ではありません。
- **旧0.2.4 CLI r1のハイレゾFLAC実証:** 44.1/48/88.2/96/176.4/192 kHz、16/24-bit、mono/stereoの24条件で3方向の元PCM比較72/72完全一致。20bitネイティブFLAC・20bit宣言WAV/WAVE_FORMAT_EXTENSIBLEは非対応。20有効bitを通常24bit PCMに格納する場合は24bit形式として完全可逆です。[高サンプルレート検証](docs/CLI-R1-VALIDATION.md#high-resolution-flac-extension-check--ハイレゾ対応範囲の実証追補)。

MP3では改訂したポリフェーズ窓、過渡音ブロック切替、ステレオ適応、多桁三値ビット配分、量子化の閉路制御などを用います。特殊な再生規格を求めず、標準ファイル形式に出力する試みです。FLACは試験条件でPCM完全一致、MP3は非可逆です。

### 新機能と今回の実測

- 0.2.5/0.2.6ではFLACからMP3への直接変換・フォルダ直下の一括変換・対応タグ/cover引継ぎ、帯域制限sincのリサンプル、s16le/s24leのヘッダなしPCM標準出力が加わりました。旧CLI r1ではhelp/version・FLAC vendorのみ訂正し数値演算は未変更。今回のWLS再生成によりMP3の数値演算経路は変化。
- WLS再生成前の旧CLI-r1回帰検証：人工192kHz/24bit stereo 1秒、WAV1,152,044B→タグ付きFLAC741,361B。FLAC自前・FFmpegとの3方向の元PCM完全一致。タグなしFLACは旧新全バイト同一、タグ付きはvendorだけ差、128/192/320kのMP3旧新全バイト同一。RAW5条件も旧新一致し、FFmpegへ正しく渡せました。リサンプルとMP3は原音可逆ではありません。
- 48kHz直接出力48,000frame（24bit 288,000B／16bit 192,000B）。MP3経由で50,155frame（1.0449秒、gapless未対応）、その24bit出力は16bit拡張で真24bit復元ではありません。native20bitとWAV extensible未対応、物理DAC・Android未検証。
- 103.97dBは192kHzの1kHz+48kHz診断信号を44.1kHzへ変換し純1kHz参照と比較した限定値。全阻止帯域保証・MP3品質とは別。**旧0.2.6の独立観測**で1秒約8MiB、5秒約33MiB（観測下限）、5秒入力の先頭出力約0.525秒（直接）／2.396秒（MP3経由）。全ファイル保持後のPCMパイプ出力で、固定RAMや逐次低遅延ストリーミングは未実現。[今回の詳細と制約](docs/CLI-026-R1-VALIDATION.md)。

### 旧版比較結果と限界

旧0.2.4で人工1秒信号2種・同一FFmpeg復号器・既定libmp3lameとの公称ビットレート比較で、波形SNRは **6条件中5条件でTRIAが高い**結果でした。ただし320 kbps固定複合音ではLAME 77.19 dB、TRIA 49.17 dBと大きく劣りました。遅延同期・ゲイン無補正で、実出力バイト数も異なります。音質全体が優れるとは限りません。過去の単一聴取者A/Bの選好は分かれており、厳密な二重盲検ABXは未実施。VBR/ABRエンコード、MPEG-2/2.5等、一部仕様は未対応。現在のCLIは音声全体を保持するため、実行ファイルの小ささが作業RAM上限になるわけではありません。

### 使うには

上記のコマンドでソースからビルド、動作確認、エンコード・デコードができます。対応Linux向けの同梱実行ファイルは `./bin/tria_codec`（x86-64 ELF、GNU/Linux動的ライブラリ依存）です。**既存ファイルを上書きする可能性があるため、必ず新しい出力ファイル名を指定してください。** フォルダ直下のみ変換し、一括処理の途中で失敗しても既出力が残る場合や同名が衝突する可能性があります。RAW再生側はrate/channel/sample formatを明示。元0.2.6の未対応だった `--help`/`--version` と旧版vendorは **CLI r1で修正済み**。いずれも標準出力で正常終了、Cargoは0.2.6のまま。旧CLI-r1のみの回帰試験では元0.2.6音声と一致しましたが、今回のWLS再生成でMP3出力は変化しています。FLACおよびネイティブ／直接リサンプルPCMの結果は記録された条件で一致しています。 `verify_codec.sh` はFFmpeg/Pythonを独立照合に使います。実際の符号化・復号に外部FFmpegは不要です。

### 過去の研究資料（WLS再生成前）

- [図解紹介（日本語PDF）](docs/INTRO-JA.pdf) · [Markdown](docs/INTRO-JA.md)
- [正式論文（日本語PDF）](docs/PAPER-JA.pdf) · [Markdown](docs/PAPER-JA.md)
- [証拠と方法](docs/EVIDENCE.md) · [独立ビルド容量](docs/independent-build-sizes.csv) · [新規比較測定値](docs/independent-quality-results.csv) · [図表の由来](docs/FIGURES.md)

[Historical 0.2.4 CLI r1 linked PDFs / 旧版のリンク付きPDF](docs/archive/0.2.4-r1/README.md).

**Maintenance addenda / 修正追補:** [0.2.6 CLI r1 build, regression and operating limits](docs/CLI-026-R1-VALIDATION.md) · [0.2.6 updated research evidence / 最新研究根拠](docs/026-VALIDATION.md) · [0.2.4 CLI r1 historical validation](docs/CLI-R1-VALIDATION.md). [Current regenerated-WLS addendum (EN)](docs/PROVENANCE-REVISION-EN.md) · [今回のWLS再生成補遺（JA）](docs/PROVENANCE-REVISION-JA.md). Earlier 0.2.4 and 0.2.6 CLI-r1 measurements and research files are retained as historical, version-specific evidence; the current revision has no new broad perceptual study. 旧0.2.4とWLS再生成前の0.2.6 CLI r1の測定・研究資料は版別の歴史資料として保持し、新版の広範囲聴感評価は未実施です。

## Development / 開発について

I direct the research, define the constraints and make final decisions as DAI-TRIA (formerly DAI0654-TRIA). Development uses GPT, Gemini, MUSE and Dots extensively, including exploratory ideas, design, implementation, testing, independent internal checks, documentation and translation. Gemini implemented the codec; Dots performed independent rebuilds and tests and prepared the research documents. AI translates and prepares English text under my supervision. Internal checks are not external peer review.

DAI-TRIA（旧 DAI0654-TRIA）が研究の方向・制約・最終判断を担っています。GPT、Gemini、MUSE、Dotsを全面的に活用し、設計、実装、試験、独立内部確認、文書作成・翻訳を進めています。コーデック実装はGemini、独立再ビルド・試験・研究文書化はDotsが担当。AIによる翻訳・英文作成をDAI-TRIAが監修しています。内部確認は外部査読ではありません。

Original author-controlled materials are offered under [Apache-2.0](LICENSE); third-party works, standards, tools and trademarks retain their respective terms. See [runtime notices](licenses/README.md) for the Rust standard library and runtime. [Source-provenance notice](SOURCE-NOTICE.md) and [provenance record](PROVENANCE.md) distinguish the regenerated WLS window from normative table provenance and remaining redistribution-rights questions. Support is entirely optional; nothing is required to use the source under its license.

自作分については権利を有する範囲で [Apache-2.0](LICENSE) を適用します。第三者の資料・規格・ツール・商標にはそれぞれの条件が適用されます。同梱実行ファイルに使用するRust標準ライブラリなどの表示は [licenses/README.md](licenses/README.md) に記載。標準数値表の取得来歴等に関する未確認事項は [SOURCE-NOTICE.md](SOURCE-NOTICE.md) と [PROVENANCE.md](PROVENANCE.md) に明記しました。支援は完全に任意です。ライセンスに従ったソース利用に支援は必要ありません。
