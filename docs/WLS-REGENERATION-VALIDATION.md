# 0.2.6 WLS regeneration + CLI r1: independent validation / WLS再生成版の独立検証

DAI0654-TRIA · 2026-12-31 · Separate research candidate, not a claim of public-release clearance.

## Source and change scope / 正本・変更範囲

The upstream archive named `TRIA-Codec-RS-0.2.6-public-ready-Apache-2.0.zip`, 103,973 B, 23 files, SHA-256 `0e8a9bf438ac51d626ff21b24af6c2126663217cd60262aa5afcf8ec15c17352` was preserved. Compared with initial v0.2.6, `src/mp3/tables.rs` changes the 256 half-window values and comments; `tools/generate_wls_window.py` and `PROVENANCE.md` are new. All other upstream code is identical. The previous CLI r1 corrections to main and FLAC vendor were absent, so the exact previous corrected files have been restored; Cargo/lock remain 0.2.6. The candidate documents acknowledge reported provenance and numerical tolerance instead of claiming legal certification or bit equality. The historical `wls-upstream-source-diff.csv` compares the two untouched upstream source archives; it does not hash the later candidate documentation corrections. The numerical window, generator and other audio algorithms are unmodified from new upstream. Compared with the accepted old CLI r1, the only changed Rust file is `src/mp3/tables.rs`.

元ZIPは保全。初版0.2.6からWLS半窓256値・コメント、生成器・来歴記録のみ変更。CLI r1への前回の2ファイル修正が戻っていたため同一バイトで復元。新窓や音響演算には独自変更なし。文書は開発側出典申告と独立数字・権利未確認を区別。旧CLI r1比ではRust変更1ファイルのみ。

## Independent WLS reproduction / 数値再現

Python3/NumPy 2.3.5, upstream generator `--verify`, 256 half coefficients representing a symmetric 511-tap prototype. Maximum absolute stored/generated difference 4.751e-15 ≤ 1e-11; not bit-for-bit (exact binary64 matches 0/256 in the comparison). All 256 old/new coefficients changed; maximum difference 1.114158965e-6; relative L2 9.9610e-5. A separate internal audit using an SVD formulation reported rank 256, condition number 45.393 and a 5.178e-15 maximum difference, within the same tolerance; this audit result is separately reported, while the included comparison script reproduces the direct generator and FFT checks. The new design does not reconstruct the old undocumented coefficient array.

Same upstream 65,536-point FFT grid for both old and new:

| Metric | Old window | Regenerated | Observation |
|---|---:|---:|---|
| Max absolute normalized passband ripple, <= 0.4fc | .000762439 | .000702852 | smaller |
| Power-complementarity max abs error, 0..fc plus counterpart | .000796582 | .000918046 | larger |
| Max stopband magnitude >=2.0fc, dB | -81.1012 | -78.9578 | worse |
| Max stopband magnitude >=2.2fc, dB | -97.2777 | -98.2927 | better |
| Midpoint h[256] | .01794358460277 | .01794443840383 | changed |

The index 0 butterfly-ratio target is not constrained by the generator (indices 1–7 are); its generated ratio ~0.8179 versus 0.6000 is outside target. Do not claim all nominal ratios are matched. fc is pi/64; the stopband values have different domains. Filter-response statistics do not determine all psychoacoustic outcomes. The old Kaiser/Remez description is superseded for this regenerated array. The earlier WLS design and source provenance are developer reports, not independently certified clean-room evidence.

生成器の絶対許容差1e-11に対して4.751e-15で一致、binary64の完全一致とは異なる。旧新窓の256値は全て変化。深い阻止帯域は改善、一方2.0fc以降の最大漏れ・電力相補誤差は悪化。周波数条件や聴感を一つの数値で一般化しない。

## Executable build and regressions / 実ビルド・回帰

The current stripped Cargo/Linux x86-64 binary is **682,376 B** (unchanged from original 0.2.6 and older CLI r1). Rust 1.63.0 / LLVM14.0.5, no external Rust crates, opt3 LTO, dynamic GNU/Linux system libraries. Stripped standalone rustc -O -D warnings: 727,432 B. Cargo SHA `59c4369a1f982f3cd699dc24d3d506f86540584fb36ea498759a558d274b661f`. Full self-tests and original verify script with FFmpeg7.1.6 completed: 8 FLAC cross-decode directions exact, 12 MP3 direction checks passed script thresholds, two short-block and two metadata/cover tests. 1 second synthetic 192kHz/24bit stereo full FLAC file with tags/PNG 741,361 B, untagged 741,090 B: both **byte-identical** to prior CLI r1, all three PCM comparisons exact. Retested 24 combinations across 44.1/48/88.2/96/176.4/192 kHz, 16/24-bit, mono/stereo: **72/72** PCM compares exact. Valid 20-significant-bit samples in PCM24 exact; native 20-bit FLAC (valid and FFmpeg exact) and WAVE_FORMAT_EXTENSIBLE inputs still reject.

| Artificial test | Old CLI r1 | Regenerated CLI r1 |
|---|---:|---:|
| MP3 stereo self, 128k | 63.04 dB | 62.89 dB |
| MP3 stereo self, 192k | 71.34 dB | 70.14 dB |
| MP3 stereo self, 320k | 72.33 dB | 70.86 dB |
| Mono self 128/192/320k | 78.55/78.57/78.57 | 77.70/77.72/77.72 |
| Stereo TRIA→FFmpeg, 128/192/320k (different synthetic test) | 49.00/49.16/49.17 | 48.73/48.87/48.89 |
| Hi-res resampler pure-reference diagnostic | 103.97 dB | 103.97 dB |

These are waveform SNR results on specific synthetic inputs, not perceptual scores or general codec comparisons. Historical LAME comparisons/listening tests refer to the old prototype. MP3 bitstreams and decoded WAVs change with the new prototype: on the same nonmusical 192k24 source, FLAC→MP3 128/192/320k sizes remain 16,947/25,306/42,024 B, all FFmpeg decode paths complete, encoded and decoded bytes differ. Direct RAW outputs native192k24 and direct48k16/24 match prior bytes; via-MP3 raw outputs differ but lengths/valid playback format remain unchanged. All 5 raw streams were received byte-exactly by FFmpeg. All checked metadata, cover, CLI, folder conversion and error cases passed. Neither a real DAC test nor lossless MP3. The prior preview's 50,155 frames at48k are still 1.044895833 s (gapless not handled); s24le via MP3 expands 16-bit PCM; whole-file buffer/length-dependent RAM remains, not bounded incremental streaming. Earlier 0.2.6 stream memory/latency measurements remain historical, not rerun here. 103.97 dB remains a specific 1kHz+48kHz to pure1kHz diagnosis, not full stopband guarantee.

新候補682,376B維持。FLACハイレゾ72/72、MP3相互動作12方向、タグ・短block試験全合格。旧新MP3のビット列と復号PCMは変わる。自己試験SNRと同一FFmpeg復号の人工信号SNRは小幅低下したため旧版の品質比較値を新窓へ転載しない。研究候補として有力な理由は生成器再現性であり、聴感改善保証ではない。

## Reproduce / 再現

- Rust 1.63.0 `cargo build --release --offline --locked`; `./bin/tria_codec self-test`; `bash verify_codec.sh` (for external tests FFmpeg and Python3 required).
- `python3 tools/generate_wls_window.py --verify src/mp3/tables.rs` (requires NumPy; do not use `--update` on the fixed release). The generator originally prints "exact reproducible match" but checks 1e-11 tolerance, not equality.
- `python3 tests/compare_wls_windows.py /path/to/old/tables.rs src/mp3/tables.rs --output window-retest.json` (provide the previously archived old table; NumPy).
- `python3 tests/wls_feature_probe.py ./bin/tria_codec --baseline /path/to/old-r1/tria_codec --output feature-retest.json`.
- `python3 tests/flac_hires.py ./bin/tria_codec --output hires-retest.json`; `python3 tests/flac_20bit_probe.py ./bin/tria_codec native20-retest.json`.

All tests generate artificial mathematical signals, no original recordings/music are shipped. Historical scripts/data in previous reports have their own baseline-specific contracts. See also PROVENANCE.md, SOURCE-NOTICE.md. Code authorship and normative values remain distinct, and independent verification does not settle their rights or legal provenance.
