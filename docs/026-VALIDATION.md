# 0.2.6 and 0.2.6 CLI r1: evidence register / 検証記録

DAI0654-TRIA, 2026-12-31. The previous 0.2.4 research and CLI-r1 addendum are historical. This note separates the 0.2.5/0.2.6 upstream feature development, independent new feature checks and the narrow 0.2.6 CLI r1 maintenance revision.

- Upstream source ZIP v0.2.5: SHA256 3b7157c90ca7dbb1872e348ef945da6c91a2f4265d2ab791073f8b27b426774a, 95,973 B.
- Upstream source ZIP v0.2.6: SHA256 d0e1641edc1213117c35da31a0658daa01996dd9a23fc02b641d1d2178a55118, 97,421 B, 21 members CRC checked, 15 Rust files, 324,156 B/8870 lines.
- Independent build package (original 0.2.6): SHA256 7f6ba0522d58dc1e0129fbb3e92cf4efff77b1870973b414cf091a2e6d3f9014, 769,987 B.
- Separate independent audit ZIP: SHA256 9ec535150551461d4d27473e0fabbdfada37049498f551b3948f1064f83cf85a. Original archived code and build files are not distributed in this research-publication package.

Official Rust 1.63.0 LLVM14.0.5, Debian 13 Linux x86-64. Cargo original 0.2.6 682,376 B, plain -O/strip 727,432 B (reproduced independently). The 0.2.6 CLI r1 modifies only main.rs help/version/r1 display and flac/encoder.rs vendor string, source total 324,517 B. Final Cargo r1 682,376 B SHA256 ddae57741753082ea2edd3dd9f0475dddd0e63c3ac4f02176fd02540e215c710. Independent plain r1 727,432 B SHA256 b4323ce7f70228f1fe2792e251e6aeca2de8079f9cc45d4e6da4dd4f4ac8ccca. Corpus comparisons use synthetic nonmusical material; they are finite function and byte-regression tests, not perceptual or product certification.

## Data files / データ

- 026-source-diff.csv: changed source file inventory; contents not reproduced.
- 026-main-features.json: base 0.2.6 feature probe (997/7303/48000 Hz artificial fixture).
- 026-independent-feature-tests.json: independent second 1kHz+48kHz base signal, tag carry and raw output, SNR and frequency-dependent sampled tone tests; diagnostic paths are redacted.
- 026-ram-ttfb.json: pre-r1 base 0.2.6 independent duration scaling, three one-second runs and one five-second run per mode. Post-exec VmHWM sampled every 2 ms, only a lower bound of actual peak. The separate wait4 measure can include inherited parent memory. No claim of device latency, realtime certification or fixed memory.
- 026-r1-main-features.json: before/after 0.2.6 main build regression including all five raw PCM paths, tagged and untagged FLAC, three MP3 rates and folder conversion.
- 026-r1-independent-cargo.json and 026-r1-independent-plain.json: additional independent r1 comparisons with two separate executable builds. CLI help/version exit 0; invalid command exit 1. Vendor-only tagged FLAC difference, matching audio bytes; MP3 is lossy and matching version outputs do not mean PCM fidelity to input.
- 026-figure-data.json and 026-memory-summary.csv: numerical values for new figures; 026-figure-data.json contains data but no audio samples.

## Scope / 範囲

No 0.2.6 LAME listening or original corpus quality rerun; the 0.2.4 comparisons are retained only as past research. FLAC native 16/24-bit, actual native20 rejected; s24 storage after MP3 decode is expanded 16-bit. Unsupported WAVE_FORMAT_EXTENSIBLE, gapless preview and physical DAC validation remain unimplemented or untested as applicable. No privacy-bearing paths, original code, compiled artifacts, recordings or music are in this package. Standard-table source/rights remain an open question: SOURCE-NOTICE.md. Public release not performed.
