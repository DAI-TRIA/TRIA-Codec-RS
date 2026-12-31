# TRIA-Codec-RS 0.2.4 CLI r1 — Validation addendum / 表示・CLI修正版の検証追補

DAI0654-TRIA · 31 December 2026

The original v0.2.4 research paper, introduction, figures and measurements remain the historical record. This addendum records a narrow maintenance revision, not a new codec algorithm, a new quality comparison or a new Cargo package version. The release identifier used here is **0.2.4 (CLI r1)**; the Cargo version remains 0.2.4.

## Changes / 変更点

Only the following two Rust implementation files changed relative to the original v0.2.4 source:

- `src/main.rs`: correct the usage version banner; add explicit `--help` (usage to stdout, exit 0), `--version` (stdout, exit 0, `tria_codec 0.2.4 (CLI r1)`). An absent or unrecognized command still reports usage/errors on stderr and exits 1.
- `src/flac/encoder.rs`: the vendor string for FLAC VORBIS_COMMENT is now `TRIA-Codec-RS 0.2.4` rather than `TRIA-Codec-RS 0.1.7`. The string length is unchanged. The numerical encoder/decoder paths and format tables were not changed.

Cargo.toml, Cargo.lock, the other Rust files, upstream test script, LICENSE and NOTICE remain byte-identical to the original. This repository README, this addendum, the regression test/report and the source-provenance note are maintenance documentation. The original Gemini archive is unchanged, and the original paper remains unchanged; this publication revision adds a separately labeled follow-up section.

元研究のv0.2.4と区別した表示・CLI修正版r1です。Cargoの版は0.2.4のまま。main.rsの使用法・バージョン表示・コマンド処理とFLAC encoder.rsのvendor文字列のみ修正。数値処理、三値の判定、標準符号表・学習済み資産は変更していません。

## Independent builds / 再ビルド

Official Rust 1.63.0 (LLVM 14.0.5), Debian 13 GNU/Linux x86-64; external Rust crate count remains zero. The official compiler/standard library/Cargo download checksums were verified before using the toolchain.

| Build | Original v0.2.4 bytes | CLI r1 bytes |
|---|---:|---:|
| Cargo release, opt3/LTO/strip | 625,032 | **625,032** |
| Plain rustc -O, stripped | 661,896 | **661,896** |

New Cargo release SHA-256:

```text
20fc123b3351aa5e6e38df4c799c532800eb6ae1143c7ab9dcab693a876026b4
```

New plain stripped executable SHA-256:

```text
e76b7476fc9f8e0a123f9384ed41316c50bf00494432c35df8ac968259f47eab
```

A separate independent plain rebuild produced the same r1 size and SHA in these conditions; this is not a general claim of bitwise reproducibility across hosts, compiler versions and build environments. The included binary is the Cargo release ELF PIE for x86-64 GNU/Linux, dynamically linked to libc, libm and libgcc_s. The previous single-purpose experimental binary size measurements remain historical; no new separate-product binary is distributed.

実行サイズは統合Cargo 625,032B（610.38KiB）、plain strip 661,896Bと、修正前と全く同じ。Rust外部crateなし、OS動的ライブラリ依存あり。Android/Windows向けバイナリではありません。

## Verification / 変更後検査

The unmodified upstream `verify_codec.sh` completed with Rust 1.63.0 and FFmpeg 7.1.6: all built-in tests passed, all eight external FLAC direction checks preserved PCM exactly, all twelve MP3 external direction checks passed the script's correlation/SNR acceptance thresholds, both short-block checks and both metadata/cover extraction checks passed. Self-test 128 kbps stereo SNR 63.04 dB was reproduced. These numerical checks are finite artificial-signal tests, not a comprehensive codec-format certification or evidence of universal auditory superiority.

A new original-versus-r1 regression uses only arithmetic PCM signals with short chirps, zero samples, extreme samples and non-block-aligned 4097-frame length. It verifies the actual previously distributed original Cargo binary against the new r1 Cargo binary.

| Check | Result |
|---|---:|
| CLI `--help`, `--version`, missing and unknown commands | 4/4 expected exit/stdout/stderr |
| FLAC 32/44.1/48 kHz × mono/stereo × 16/24-bit × tagged/untagged | 24/24 audio frames and PCM identical |
| FLAC untagged whole encoded file | 12/12 exact |
| FLAC tagged whole encoded file | 12/12 only the vendor string changed |
| FLAC old + new, self and FFmpeg full PCM reconstruction | 96/96 exact |
| MP3 32/44.1/48 kHz × mono/stereo × 128/192/320 kbps | 18/18 encoded bytes, self-decoded WAV and FFmpeg-decoded PCM equal between original and r1 |

The MP3 check compares the lossy encodings and their decoded results between the versions. It does not assert equality between decoded MP3 and the original PCM. For tagged FLAC, the full binary difference is exactly the substitution of the old vendor string by the corrected vendor string; the STREAMINFO, frame bytes, other tags and reconstructed PCM are unchanged. An independent additional reviewer repeated three FLAC conditions and three MP3 conditions using the r1 plain and Cargo binaries; the same conclusions were obtained.

付属自己検査及び外部相互復号・プリエコー・タグ検査全PASS。新規回帰試験ではCLI4条件、FLAC24条件、MP3 18条件に合格。FLACタグなし12件はファイル全体が同一、タグあり12件はvendorのみ変更。原PCM復元は旧新双方、自前・FFmpegデコーダですべて完全一致。MP3は同じ非可逆符号化結果・復号結果を旧新で全バイト比較しています（原PCMとの完全一致ではない）。外部の音楽・録音は使用していません。

### Reproduce / 再現

```sh
RUSTFLAGS="-D warnings" cargo build --release --offline --locked
./target/release/tria_codec --version
./target/release/tria_codec --help
./target/release/tria_codec self-test
bash verify_codec.sh
python3 tests/cli_r1_regression.py /path/to/original-0.2.4-cli ./target/release/tria_codec --output cli-r1-check.json
```

Use the original, independently built v0.2.4 executable to make the old/new regression; its Cargo release SHA-256 in this study was a36c109a5c19706bb403b17c53edbb14625ca3212d169608f5a71e274d1b0a25. A new JSON output is required. The script checks the CLI behavior, tagged and untagged FLAC/data and PCM, and MP3 full byte equality. The complete measured report is [cli-r1-regression.json](cli-r1-regression.json). FFmpeg is a test dependency, not required for codec operations.

Original numerical research results are preserved as historical measurements, not reclassified as new independent perceptual results. No third-party music, private project internals, raw recording or credential is included. The actual source-provenance questions are noted in [SOURCE-NOTICE.md](SOURCE-NOTICE.md).

## High-resolution FLAC extension check / ハイレゾ対応範囲の実証追補

The existing implementation was tested at six higher sample rates without adding a feature or changing the FLAC block size. On **44.1/48/88.2/96/176.4/192 kHz × 16/24-bit × mono/stereo**, all **24 conditions** passed: r1 self-decoding, r1-to-FFmpeg decoding, and FFmpeg-to-r1 decoding each restored the entire original PCM exactly (72/72 comparisons). FFprobe independently recognized all rate/channel/bit-depth combinations. Each test had 4097 frames except the 192 kHz/24-bit/stereo case, which used 192,000 frames (1 second). All inputs are new artificial arithmetic waveforms. No original recording or musical composition was used.

For the one-second **192 kHz / 24-bit / stereo** arithmetic fixture, the measurements were:

| Measurement | Value |
|---|---:|
| PCM payload | 1,152,000 B |
| Input WAV | 1,152,044 B |
| r1 FLAC | 844,367 B |
| FFmpeg reference FLAC | 869,480 B |
| r1 file encode wall-time | 0.07382 s |
| r1 file decode wall-time | 0.020544 s |
| Self and both external PCM checks | Exact |

Timing includes external process invocation and file I/O and was taken once in this environment. The file-size figures include all file header bytes. This is not a rerun of the developer's earlier 192 kHz/24-bit waveform report (679,426 B, 0.064 s encode, 0.016 s decode), whose input waveform is unspecified here. FLAC's size and runtime depend on the signal, encoder options, metadata and environment; rates/depths are demonstrated here, not generic compression or speed superiority.

**Native 20-bit is not supported in this revision.** Existing input/output and decoder gates explicitly accept 16/24-bit. Arithmetic 20-significant-bit values stored as ordinary 24-bit PCM (low four bits zero) are losslessly handled as **24-bit** audio, not native 20-bit. A legacy tag-1 WAV declaring 20-bit depth and a WAVE_FORMAT_EXTENSIBLE WAV declaring 20 valid bits / 24 storage bits (tag 65534) were rejected, exit 1, without creating output. A separate independent reviewer created a structurally valid native 20-bit FLAC with verbatim frame, CRC-8/CRC-16 and MD5; FFprobe identified 20-bit and FFmpeg decoded it exactly. The r1 decoder correctly returned an unsupported-20-bit error and did not create an output file. A true 20-bit support implementation, WAVE_FORMAT_EXTENSIBLE parsing, new block-size policies and broad format certification are outside this revision.

ハイレゾ対応はソースを変更せず独立再検証しました。44.1/48/88.2/96/176.4/192kHz×16/24bit×mono/stereoの24条件、実際に3方向の全PCM比較72/72およびffprobe設定照合24/24が成功。192k/24bit/stereo 1秒の別人工音ではWAV 1,152,044B→FLAC844,367B、全PCM一致。時間は単回のファイルI/O・起動込み0.07382/0.020544秒。開発側の既報679,426B等とは波形・測定条件が異なるため同じ結果を再現したと扱いません。

**20bitネイティブ形式への直接対応は未実装**です。通常24bit PCMの低位4bitが0の20有効bitは24bitファイルとして完全可逆。20bit宣言WAV、20valid/24storageのWAVE_FORMAT_EXTENSIBLE、妥当な20bit FLACの直接入力はexit 1で拒否し出力作成なし（後者は独立FFmpegで完全復元・ffprobe20bit確認）。対応する16/24bitと区別します。正式なハイレゾ拡張・新規8192自動ブロック構成等の実装は変更していません。

Evidence / 再現（コード配布物が別途必要 / Requires the separate source-code distribution）:
```sh
python3 tests/flac_hires.py ./bin/tria_codec --output hires-new.json
python3 tests/flac_20bit_probe.py ./bin/tria_codec native20-new.json
```
- [flac-hires.json](flac-hires.json): all 24 rate/depth/channel cases, data sizes, timings, exactness, PCM hashes and WAV negative cases.
- [flac-20bit-probe.json](flac-20bit-probe.json): separate independent 192k/24 test, effective20-in-24, valid extensible WAV and valid native20 FLAC counterexample.
All fixtures are generated temporarily by the accompanying scripts. No trial audio files are distributed.
