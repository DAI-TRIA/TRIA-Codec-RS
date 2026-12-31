# TRIA-Codec-RS

[English](#english) | [日本語](#日本語)

## English

TRIA-Codec-RS is an independent Rust implementation of FLAC and MPEG-1 Layer III (MP3) encoding and decoding. The same standard-compatible file formats are retained, while some internal encoding choices use TRIA's three-value controls: decrease, hold, or increase. The project began as part of research into an audio toolbox for Android; this implementation is not an Android release, and its design is not inherently restricted to a particular CPU or device. This repository separates the codec from the wider TRIA system. The current build is **0.2.4 (CLI r1)**, a narrow version-display and command-line correction to the original 0.2.4.

### What is here

- The complete CLI r1 Cargo release executable compiled independently on x86-64 GNU/Linux is **625,032 bytes (610.38 KiB)**. It includes both codecs, both directions, tagging, and CLI functions. External Rust crates: zero; it still depends on Linux system shared libraries.
- Independent minimum-purpose measurement wrappers were **444,808 B for MP3 encoding** and **379,272 B for FLAC encoding**. These are research size measurements, not separately distributed executables. The MP3 and FLAC encoder implementation source files are 85,541 B and 25,794 B respectively, excluding shared code.
- After independent recompilation, 24/24 FLAC cross-decode directions restored PCM exactly (32/44.1/48 kHz, 16/24-bit, mono/stereo); 36/36 MP3 cross-decode directions ran successfully (three sample rates, 128/192/320 kbps CBR, mono/stereo). These are finite nonmusical signal tests, not complete format certification.
- **High-resolution FLAC verification (CLI r1):** 44.1/48/88.2/96/176.4/192 kHz, 16/24-bit mono/stereo, 24 conditions × three independent PCM comparisons = 72/72 exact. Native 20-bit FLAC and 20-bit/WAVE_FORMAT_EXTENSIBLE input are unsupported; 20 significant bits inside ordinary 24-bit PCM remain 24-bit storage. [High-resolution validation](docs/CLI-R1-VALIDATION.md#high-resolution-flac-extension-check--ハイレゾ対応範囲の実証追補).

The MP3 encoder uses a revised polyphase filter window, transient block selection, adaptive stereo, multi-digit ternary bit allocation, and feedback around quantization. This is an implementation of ordinary MP3 files, not a new file format. The FLAC path preserves exact PCM in the tested cases; MP3 is lossy.

### Comparison and limitations

In a new independent comparison against FFmpeg's default libmp3lame with the same decoder and two artificial one-second signals, TRIA had higher waveform SNR in **5 of 6** nominal-rate comparisons. The negative result matters: on the 320 kbps fixed-tone input, LAME scored 77.19 dB against TRIA's 49.17 dB. Delay was aligned, but gain was not normalized; nominal rates are matched, actual file lengths differ. This is not a general perceptual ranking. Historical one-listener A/B trials were mixed, and rigorous double-blind ABX is still pending. VBR/ABR encoding, MPEG-2/2.5 and various other optional MP3/FLAC modes are not implemented. The CLI currently buffers whole audio data, so executable size is not a working-memory limit.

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
```

For the prebuilt executable, replace `./target/release/tria_codec` with `./bin/tria_codec`. The binary is an x86-64 ELF PIE, dynamically linked to `libc.so.6`, `libm.so.6`, `libgcc_s.so.1` and the GNU/Linux dynamic loader. It is not a Windows or Android executable. **Use a new output filename each time:** the upstream CLI can overwrite existing files. The original 0.2.4 had a stale `0.1.7` banner and FLAC vendor string; **CLI r1 fixes both**. `--help` and `--version` now print to stdout and exit 0; Cargo remains 0.2.4. Retesting found the same executable size, exact FLAC audio, identical MP3 output bytes for the tested old/new cases, and only the intended vendor change for tagged FLAC. `verify_codec.sh` additionally uses FFmpeg and Python for external validation, not codec execution.

### Research documents

- [Illustrated introduction (English, PDF)](docs/INTRO-EN.pdf) · [Markdown](docs/INTRO-EN.md)
- [Formal research paper (English, PDF)](docs/PAPER-EN.pdf) · [Markdown](docs/PAPER-EN.md)
- [Evidence and methods](docs/EVIDENCE.md) · [Independent build sizes](docs/independent-build-sizes.csv) · [New comparison measurements](docs/independent-quality-results.csv) · [Figure sources](docs/FIGURES.md)

## 日本語

TRIA-Codec-RSはFLAC（可逆）とMPEG-1 Layer IIIのMP3（非可逆）をエンコード・デコードするRust製の独立コーデックです。既存の標準ファイル形式は変えず、内部の一部判断へTRIAの三値制御「減らす・保持・増やす」を用います。当初はAndroidで使う音響ツールボックスの研究から始まりましたが、現時点の同梱物はLinux向けです。将来の設計は特定端末・CPU・規模に限定していません。本リポジトリはTRIA本体と分離したコーデックの配布候補です。現在は **0.2.4 (CLI r1)**、元0.2.4の表示・CLIだけを修正した版です。

### 実装・大きさ

- x86-64 GNU/Linuxで独立ビルドしたCLI r1のCargo release統合実行ファイルは **625,032 B（610.38 KiB）**。両形式のエンコード／デコード、タグ、CLI等を含みます。外部Rustクレート0ですが、Linux共有ライブラリには依存します。
- 単用途容量測定用フロントエンドは **MP3エンコード444,808 B、FLACエンコード379,272 B**。これらは研究上の測定用で、個別配布実行ファイルではありません。MP3／FLACエンコーダーの実装ファイル実長は85,541 B／25,794 B、共通コード等は別です。
- 独立再ビルドでFLACは32/44.1/48 kHz、16/24-bit、mono/stereoの24/24交差経路でPCM完全一致。MP3は3サンプルレート、CBR128/192/320 kbps、mono/stereoの36/36交差経路の復号成功。非楽曲の人工信号での限定試験で、完全規格認証ではありません。
- **ハイレゾFLAC実証（CLI r1）:** 44.1/48/88.2/96/176.4/192 kHz、16/24-bit、mono/stereoの24条件で3方向の元PCM比較72/72完全一致。20bitネイティブFLAC・20bit宣言WAV/WAVE_FORMAT_EXTENSIBLEは非対応。20有効bitを通常24bit PCMに格納する場合は24bit形式として完全可逆です。[高サンプルレート検証](docs/CLI-R1-VALIDATION.md#high-resolution-flac-extension-check--ハイレゾ対応範囲の実証追補)。

MP3では改訂したポリフェーズ窓、過渡音ブロック切替、ステレオ適応、多桁三値ビット配分、量子化の閉路制御などを用います。特殊な再生規格を求めず、標準ファイル形式に出力する試みです。FLACは試験条件でPCM完全一致、MP3は非可逆です。

### 比較結果と限界

新規人工1秒信号2種・同一FFmpeg復号器・既定libmp3lameとの公称ビットレート比較で、波形SNRは **6条件中5条件でTRIAが高い**結果でした。ただし320 kbps固定複合音ではLAME 77.19 dB、TRIA 49.17 dBと大きく劣りました。遅延同期・ゲイン無補正で、実出力バイト数も異なります。音質全体が優れるとは限りません。過去の単一聴取者A/Bの選好は分かれており、厳密な二重盲検ABXは未実施。VBR/ABRエンコード、MPEG-2/2.5等、一部仕様は未対応。現在のCLIは音声全体を保持するため、実行ファイルの小ささが作業RAM上限になるわけではありません。

### 使うには

上記のコマンドでソースからビルド、動作確認、エンコード・デコードができます。対応Linux向けの同梱実行ファイルは `./bin/tria_codec`（x86-64 ELF、GNU/Linux動的ライブラリ依存）です。**既存ファイルを上書きする可能性があるため、必ず新しい出力ファイル名を指定してください。** 元0.2.4の使用法表示とFLAC vendorに残っていた旧版 `0.1.7` は **CLI r1で修正済み**。 `--help` と `--version` は標準出力へ表示し正常終了します。Cargoは0.2.4のままです。再検証では従来と実行サイズ同一、対象FLACの音声完全一致、MP3符号化結果の旧新全バイト一致、タグ付きFLACのvendorのみ変更を確認しています。 `verify_codec.sh` はFFmpeg/Pythonを独立照合に使います。実際の符号化・復号に外部FFmpegは不要です。

### 研究資料

- [図解紹介（日本語PDF）](docs/INTRO-JA.pdf) · [Markdown](docs/INTRO-JA.md)
- [正式論文（日本語PDF）](docs/PAPER-JA.pdf) · [Markdown](docs/PAPER-JA.md)
- [証拠と方法](docs/EVIDENCE.md) · [独立ビルド容量](docs/independent-build-sizes.csv) · [新規比較測定値](docs/independent-quality-results.csv) · [図表の由来](docs/FIGURES.md)

**Maintenance addendum / 修正追補:** [CLI r1 validation and regression results](docs/CLI-R1-VALIDATION.md). The revised research papers and illustrated introductions retain the original v0.2.4 measurements as a historical record and separately document the CLI-r1 maintenance regression and newly measured high-resolution FLAC scope; they do not reclassify earlier quality results as new tests. 改訂論文・図解版は元v0.2.4の測定を歴史的記録として保持し、CLI r1保守回帰と新たなハイレゾFLAC実測範囲を別区分で追補しています。過去の音質比較を新規実測には読み替えていません。

## Development / 開発について

I direct the research, define the constraints and make final decisions as DAI0654-TRIA. Development uses GPT, Gemini, MUSE and Dots extensively, including exploratory ideas, design, implementation, testing, independent internal checks, documentation and translation. Gemini implemented the codec; Dots performed independent rebuilds and tests and prepared the research documents. AI translates and prepares English text under my supervision. Internal checks are not external peer review.

DAI0654-TRIAが研究の方向・制約・最終判断を担っています。GPT、Gemini、MUSE、Dotsを全面的に活用し、設計、実装、試験、独立内部確認、文書作成・翻訳を進めています。コーデック実装はGemini、独立再ビルド・試験・研究文書化はDotsが担当。AIによる翻訳・英文作成をDAI0654-TRIAが監修しています。内部確認は外部査読ではありません。

Original author-controlled materials are offered under [Apache-2.0](LICENSE); third-party works, standards, tools and trademarks retain their respective terms. See [runtime notices](licenses/README.md) for the Rust standard library and runtime. [Source-provenance notice](SOURCE-NOTICE.md) records the remaining table/derivation verification questions. Support is entirely optional; nothing is required to use the source under its license.

自作分については権利を有する範囲で [Apache-2.0](LICENSE) を適用します。第三者の資料・規格・ツール・商標にはそれぞれの条件が適用されます。同梱実行ファイルに使用するRust標準ライブラリなどの表示は [licenses/README.md](licenses/README.md) に記載。標準数値表の取得来歴等に関する未確認事項は [SOURCE-NOTICE.md](SOURCE-NOTICE.md) に明記しました。支援は完全に任意です。ライセンスに従ったソース利用に支援は必要ありません。
