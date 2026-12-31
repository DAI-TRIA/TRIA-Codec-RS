# TRIA-Codec-RS 0.2.6 (CLI r1): independent build & regression / 独立ビルド・回帰検証

DAI0654-TRIA · 2026-12-31 · Isolated maintenance candidate / 隔離保守候補

## Scope / 対象

Upstream Gemini v0.2.6 (Cargo/lock 0.2.6; source ZIP 97,421 B, SHA-256 d0e1641edc1213117c35da31a0658daa01996dd9a23fc02b641d1d2178a55118) was preserved unchanged. This candidate applies only the formerly separately maintained CLI corrections: `src/main.rs` adds standalone `--help` and `--version` with stdout/exit 0, identifies CLI r1 in usage, and retains stderr/exit 1 for invalid invocation. `src/flac/encoder.rs` changes only the Vorbis vendor text from 0.1.7 to 0.2.6. The audio algorithms, coefficient tables, resampling, file overwrite behavior and Cargo version are unchanged. Native 20-bit support, gapless, incremental decoding, bounded memory and physical DAC testing are not introduced by this correction.

元0.2.6 ZIPは変更していない。修正は2ファイル。`main.rs`：`--help`／`--version`をstdout正常終了とし使用法にCLI r1を明記。無効コマンドはstderr/exit 1。`flac/encoder.rs`：Vorbis vendorの旧0.1.7を0.2.6へ。音響演算・係数表・リサンプラ・上書き挙動・Cargoの版は未変更。20bitネイティブ・ギャップレス・逐次復号・固定RAM・実DAC検証の追加ではない。`tests/cli026-r1.patch`が完全差分。

## Executable size / 実行ファイル実長

| Release / build | Bytes | Scope |
|---|---:|---|
| 0.2.4 CLI r1 Cargo (historical) | 625,032 | historical full CLI |
| 0.2.6 upstream Cargo | 682,376 | full CLI, 96/192k-rate conversion, raw output, tag conversion |
| **0.2.6 CLI r1 Cargo** | **682,376 (666.38 KiB)** | full CLI, identical size to upstream 0.2.6 |
| 0.2.6 CLI r1 independently built plain rustc -O + strip | 727,432 | independent full CLI; not included binary |

Rust 1.63.0 / LLVM 14.0.5; x86-64 GNU/Linux; Cargo opt-level=3, LTO, codegen-units=1, stripped. External Rust crates zero, dynamic system libraries libc/libm/libgcc_s and loader. Source Rust 15 files, 324,517 B (upstream 324,156, +361). Source byte length, ZIP length, executable length, working memory and speed are distinct. Bundled Cargo binary SHA-256 `ddae57741753082ea2edd3dd9f0475dddd0e63c3ac4f02176fd02540e215c710`; independent plain SHA `b4323ce7f70228f1fe2792e251e6aeca2de8079f9cc45d4e6da4dd4f4ac8ccca`. Results are not Android/ARM/Windows or hardware certification.

## Regression / 修正前後の完全一致比較

The same newly generated nonmusical mathematical mixture (997/7303/48000 Hz; 192 kHz, stereo24, 192,000 frames, one second) was used before and after correction. WAV 1,152,044 B; PCM 1,152,000 B; tagged FLAC with generated 1×1 PNG 741,361 B. All three raw PCM comparisons (self decode, TRIA→FFmpeg, FFmpeg→TRIA) were exact. The untagged FLAC file was identical byte-for-byte (741,090 B); tagged FLAC encoded frames (741,048 B) and all metadata except the corrected vendor were identical. The old/new FLAC decoded WAVs matched.

| FLAC → MP3 | Bytes | Old/new encoded bytes | Decoded comparison |
|---|---:|---|---|
| 128 kbps | 16,947 | exact | old/new WAV and FFmpeg-to-FFmpeg exact |
| 192 kbps | 25,306 | exact | same |
| 320 kbps | 42,024 | exact | same |

This equality compares the two codec builds, **not** an MP3 round trip with its original PCM. Metadata inheritance, 1×1 PNG cover bytes, title override, folder conversion of two FLAC files and `encode-mp3` FLAC autodetection also matched. Folder conversion is nonrecursive, and existing destination files may be overwritten; it has no atomic all-or-nothing batch guarantee. New filenames and a separate output directory are recommended.

同じ人工波形・タグで旧新を比較した。PCM可逆はFLACについて確認。MP3の旧新同一はMP3が原音可逆になったことを意味しない。復号は両プロセスで同結果という意味。タグなしFLACは全バイト同一、タグ付きの圧縮フレームとvendor以外のメタデータ同一。3ビットレートの旧新MP3全バイト一致、タグ変更/cover、フォルダ2件も一致。実験は既存音楽を使用せず、独立聴感比較ではない。

| Headerless stereo output | Frames | Bytes | Old/new PCM |
|---|---:|---:|---|
| native 192kHz s24le | 192,000 | 1,152,000 | exact, also source PCM exact |
| 48kHz s24le | 48,000 | 288,000 | exact, also `decode-flac --rate` WAV payload |
| 48kHz s16le | 48,000 | 192,000 | exact, 24→16 rounded/clipped |
| via MP3 128k→48kHz s16le | 50,155 | 200,620 | exact old/new |
| via MP3 128k→48kHz s24le | 50,155 | 300,930 | exact old/new; s16 shifted left 8 |

All five raw streams were received by FFmpeg with explicit format/rate/channels and returned exactly the same raw bytes. Invalid rate 0, bitrate 111, unknown option, no command and invalid CLI token rejected; `--help` and `--version` stdout, no stderr, exit 0. Independent second implementation of the validation used a different artificial signal, separately rebuilt plain binary and actual Cargo candidate; tagged vendor only, two MP3 bitrates, selected raw stream outputs and WAV resampling all matched original. Self-tests and the upstream independent-tool verification are finite checks, not a format/perceptual certification.

## Audio range and output behavior / 対応範囲と出力挙動

- The historical 0.2.4 CLI r1 high-resolution matrix restored PCM exactly in 72/72 comparisons (24 input conditions at 44.1/48/88.2/96/176.4/192 kHz, 16/24-bit mono/stereo). Those are dated measurements, not all newly rerun here. This candidate retested 192k stereo24 separately, and preserves the FLAC numerical implementation. The upstream 0.2.6 independent check of a valid native 20-bit FLAC failed with the expected unsupported bit depth despite FFmpeg decoding it correctly. Ordinary 24-bit storage with 20 significant bits is still a 24-bit input. WAVE_FORMAT_EXTENSIBLE input is not implemented.
- FLAC-to-MP3, downsampling, 24→16 and MP3 preview are not lossless. The preview returns 50,155 frames at 48 kHz (1.044895833 s) for this one-second input: 2,155 extra frames (~44.9 ms), due to codec delay/padding, no gapless handling. `--via-mp3 --s24le` carries widened 16-bit data, not recovered true 24-bit resolution. No physical DAC playback tested. Raw streams require explicit rate/channels/sample format at the receiving player.
- **Batch output, not bounded-memory live streaming.** `fs::read` loads the full input, the decoding/resample or MP3 path keeps full vectors and an output buffer, and stdout starts in `write_all`. Independent upstream 0.2.6 post-exec sampled `/proc/VmHWM` lower bounds: 1-second 3 repeats direct 8,056–8,124 KiB / via MP3 7,996–8,060 KiB; 5-second single run 33,900/33,352 KiB. Five-second first output 0.525/2.396 s, complete 0.530/2.399 s. The r1 correction does not change this data path; these specific timing/memory figures were measured before r1, not remeasured as a device guarantee. The full pipeline and its peak memory grow with input length. No fixed work arena or real-world underrun/latency claim.
- **103.97 dB is a specific anti-alias measurement**, not full-band rejection and not MP3 sound quality. The self-test mixes 1 kHz and 48 kHz in a 192 kHz source and compares resampled 44.1 kHz against pure 1 kHz over a middle interval; the independent original upstream check gave 103.971403 dB, separately 192→48 kHz 100.32695 dB. Its separate 48 kHz-output tone sweeps at 21.8 kHz −4.27 dB, 23 kHz −25.86 dB, 24.1 kHz −107.18 dB, 25.5 kHz −95.11 dB demonstrate frequency dependence. No universal anti-alias or perceptual ranking follows.
- Main r1 one-run 192k WAV→tagged FLAC wall time 0.119974 s, decode 0.030748 s; direct48k24 0.081637 s, via128k48k16 0.298619 s (including process/I/O; artificial waveform; concurrency and cache not fixed). No device realtime claim.

日本語要点：192kHz/24bitのFLACは今回もPCM完全一致。全高レート72/72は0.2.4 CLI r1歴史実測で、今回の192k実測と区別。20bit宣言/真20bit FLACは未対応。MP3経由の24bitは16bitから拡張に過ぎず、gapless未対応。RAW出力は全量計算後であり真の逐次ストリーミングではない。旧0.2.6独立観測の5秒時最大メモリ下限は約33MiB、先頭出力約0.525秒／MP3経由2.396秒。103.97dBは限定した純音参照の数値であり、全阻止帯域や聴感品質を保証しない。物理DAC実機未検証。

## Upstream verification (rerun on r1) / 付属試験の再実行

`verify_codec.sh` completed without skips: plain rustc -O -D warnings, stripped 727,432 B; all built-in self-tests passed; FFmpeg 7.1.6 external FLAC eight cross-decode directions were exact and MP3 twelve direction checks met the script's declared correlation/SNR threshold, plus two short-block and two tag/PNG checks. Its 5-second 44.1 kHz stereo16 in-memory function benchmark measured FLAC encode 55.2× realtime / decode 232.6×, MP3 192k encode 7.4× / decode 188.5× on this CPU/load; not I/O-inclusive, Android, or production device performance. See `docs/cli026-r1-upstream-verify.log`. All source files other than the declared patch remain unchanged.

## Reproduction / 再現

Build with Rust 1.63.0. `cargo build --release --offline --locked`; `./target/release/tria_codec self-test`; `bash verify_codec.sh` (Python3 and FFmpeg required for independent comparisons, otherwise the external branch is skipped). Use a fresh output location for all tests. The old 0.2.6 upstream can be obtained from an authorized original source or reconstructed in a **separate source copy** by reversing `tests/cli026-r1.patch` using `patch -R -p1` at that copy's root; build it separately. Do not patch this release in place. Then:

```sh
python3 tests/cli026_r1_features.py ./bin/tria_codec --baseline /path/to/old/tria_codec --output cli026-r1-retest.json
```

`docs/cli026-r1-features.json` gives all new regression observations; `tests/cli026_r1_independent.py`, `docs/cli026-r1-independent-cargo.json`, and `docs/cli026-r1-independent-plain.json` provide a second comparison. `tests/verify_stream_v026_original.py` and `tests/stream_scale_probe_v026.py` and their matching JSON results are the earlier unmodified upstream 0.2.6 studies, preserved with explicit version labels; the former expects the old defective help/vendor behavior and is for the old binary only. Previous .4 documents and other tests are dated historical records, not new tests of this version. No sampled recordings or externally owned musical works are embedded in the fixtures.

All AI agents worked under DAI0654-TRIA's direction; independent internal checks are not external peer review. [Source provenance / 出典と権利](../SOURCE-NOTICE.md) retains open questions on the standard numerical tables and filter derivation, and is not legal clearance. Original author-controlled work: Apache 2.0. Third-party rights unaffected.
