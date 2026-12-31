---
title: "TRIA-Codec-RS: a compact Rust audio codec with ternary decision control"
subtitle: "Historical version 0.2.4 research; v0.2.5–0.2.6 transition and independent validation"
author: "DAI0654-TRIA"
date: "31 December 2026 | Research preprint candidate"
---
# Abstract

TRIA-Codec-RS implements encoding and decoding for a restricted subset of FLAC and MPEG-1 Layer III (MP3) in Rust, with no external Rust crate or foreign-language runtime calls. The system uses signed ternary decisions and multi-digit balanced ternary control in selected encoding decisions while preserving the established external bitstream format. The inspected 0.2.4 source distribution is 91,524 bytes; the MP3 encoder implementation file alone is 85,541 bytes, and the FLAC encoder file 25,794 bytes. The reported stripped executable containing both formats, both directions and command-line utilities is 682,376 bytes. Independent Rust 1.63 recompilation yielded 661,896 B for the plain stripped CLI and 625,032 B for Cargo release (LTO/strip). Minimal single-purpose research front ends separately yielded a 444,808 B MP3 encoder and 379,272 B FLAC encoder. A previous low-frequency cross-decoder error floor was reduced from approximately 30 dB to 59–64 dB on selected 80 and 110 Hz tests following filter-window revision. The development report compares TRIA to LAME at fixed nominal bit rates: all five synthetic diagnostic cases of the final 128 kbps test have higher waveform SNR under its procedure. A sixth, MIDI-derived case was also reported higher. The same report contains negative cases, including a 320 kbps tonal test in which LAME attained 63.70 dB against TRIA's 43.51 dB, and listening preferences that differ from waveform SNR. Independent archive/source inspection, recompilation and 24 FLAC exact-PCM plus 36 MP3 cross-decode tests verify bounded compatibility and measured build sizes, but do not constitute replication of the historical LAME quality benchmark, listening trial or complete standards conformance. 

**Latest follow-up (0.2.6 CLI r1).** Direct FLAC→MP3 conversion, metadata carry-over, band-limited resampling and raw PCM pipe output extend the original work. The independently built unified Linux executable now measures 682,376 B (666.38 KiB), versus 625,032 B for 0.2.4 (a 57,344 B increase). Its narrow CLI r1 correction maintains original 0.2.6 output sizes and tested audio bytes. The PCM pipe is whole-file processing, not fixed-memory streaming; independent sampled memory grows from about 8 MiB (1 second) to about 33 MiB (5 seconds). Section 8 separately documents the newer synthetic tests and limitations. Earlier single-purpose wrapper and LAME comparisons are 0.2.4 measurements. Standard-table derivation and redistribution rights remain unresolved; this is a research candidate, not public release.

# 1. Research question and scope

Can a small, conventional-software codec use a common ternary decision mechanism to select signal-processing operations without changing interoperable file formats? This study examines that question, rather than proposing a new MP3 syntax or compression scheme. It is separate from TRIA's physical sound generation and experimental reversible waveform-storage research. The source implementation was developed with extensive AI assistance under the TRIA Toolbox and Compute-RS project. Small operating scale and CPU conditions are particular experimental choices, not permanent limits on deployment.

FLAC uses lossless integer prediction and residual representation (RFC 9639 [1]). MP3 is lossy: filter-bank transformation, psychoacoustic allocation and quantization discard waveform information; standard decoding does not require the encoder to use any particular psychoacoustic algorithm (ISO/IEC 11172-3 [2]). LAME [3] is a mature implementation used as a comparison, not the definition of the format. Interoperable playback does not prove that every optional MP3 or FLAC mode is supported.

# 2. Implementation 

## 2.1 Source, tools and packaging

The v0.2.4 ZIP was acquired from the archived release and inspected independently. Its SHA-256 is recorded in EVIDENCE.md. There are 20 file entries, their uncompressed file lengths sum to 335,561 B, and 14 Rust source files total 298,910 B (8,217 lines). The Cargo metadata lists Apache-2.0 and no external crate dependencies. The library and CLI entry points forbid unsafe Rust; the project uses ordinary integer and floating point DSP, so N6 use does not imply float-free computation. FFmpeg is used by verification scripts, not invoked as a codec backend. The original release archive contains source, documentation and tests, not the reported binary. 

| Item | Byte count | Basis |
|---|---:|---|
| MP3 encoder implementation file | 85,541 | Inspected source |
| MP3 decoder implementation file | 27,692 | Inspected source |
| FLAC encoder implementation file | 25,794 | Inspected source |
| FLAC decoder implementation file | 16,390 | Inspected source |
| MP3 module (5 Rust files) | 173,170 | Includes tables and shared module code |
| FLAC module (3 Rust files) | 44,448 | Includes module interface |
| Other Rust sources | 81,292 | Common code, CLI included |
| All Rust source | 298,910 | 14 source files |
| Distribution ZIP | 91,524 | Actual compressed archive |
| Full stripped executable | 682,376 | Developer-reported build |
| Full plain rustc stripped executable | 661,896 | Independent Linux build |
| Full Cargo release executable | 625,032 | Independent LTO/strip build |
| MP3 encode-only research front end | 444,808 | Independent minimal API wrapper |
| MP3 decode-only research front end | 383,368 | Independent minimal API wrapper |
| FLAC encode-only research front end | 379,272 | Independent minimal API wrapper |
| FLAC decode-only research front end | 371,080 | Independent minimal API wrapper |

![Measured source and independent executable sizes; separately measured research wrappers and historical full CLI.](figures/size.png)

Figure 1. Historical 0.2.4 measurements. Bytes are exact; KB in the graph uses 1,000 B. The historical full CLI is approximately 666.38 KiB; the original 0.2.4 independently built plain stripped and Cargo results were 646.38 and 610.38 KiB. The independently built minimal single-purpose wrappers invoke the same library API but omit the full command interface, tags and other operations. In a one-second mathematical composite signal, each encoder and decoder wrapper produced byte-identical output to the plain CLI, and the Cargo build matched the plain build. They are not official standalone distributions or raw algorithm code size. The MP3 encode-only wrapper is about 434.38 KiB and FLAC encode-only about 370.38 KiB. Source size is not runtime RAM or output audio size. The whole CLI includes both encoders, both decoders, tagging, WAV helpers, tests and CLI. Independent compilation used official rustc 1.63.0, LLVM 14.0.5, x86-64 GNU/Linux Debian 13, plain optimization and strip, with a second Cargo release LTO/strip measurement. The unstripped plain build was 4,228,744 B. Two independently compiled plain executables had identical lengths but different content hashes; their builds were not bitwise reproducible. The binary is a dynamically linked ELF PIE with libc/libm/libgcc_s/ld-linux; zero external crate dependencies does not mean no OS library dependencies. Different target and build profiles are not interchangeable. There is no equal-function LAME binary-size comparison. In the archived original build Cargo metadata read 0.2.4 while CLI help retained 0.1.7, a version-display defect. This was corrected in CLI r1; see the separately identified Section 7.

## 2.2 Ternary decisions

The inspected N6 module evaluates two signed ternary inputs a,b in {-1,0,+1}. Its EDMC features are E = +1 if equal else -1; D = sign(a-b); M = 0, -1, or +1 for absolute difference 0, 1, or 2 respectively; C = sign(a+b). With four ternary coefficients w, the result is

F_w(a,b) = sign(w_E E + w_D D + w_M M + w_C C). (1)

For multiple control digits, Beat2 and Beat3 represent signed integers:

q2 = t0 + 3 t1, -4 ≤ q2 ≤ +4; q3 = t0 + 3 t1 + 9 t2, -13 ≤ q3 ≤ +13. (2)

Under a given control contract, negative may conserve or suppress, zero may retain the current candidate, and positive may request more resources. The exact meaning is assigned per decision: in the default adaptive stereo route, zero selects linked LR gain and linked pink fluctuation, not necessarily an unprocessed fallback. For example, three ternary inputs can vote for a short transform at an attack, while a closed-loop allocation can retain a candidate rather than accepting a worsened numerical score. The implementation contains N6 evaluation, consensus and vote functions and balanced-ternary control types. This is local software control, not an experimental demonstration of six-cell octahedral hardware, direct ternary learning, or three-level audio sampling. It neither changes the MP3 coefficient alphabet nor requires a special player.

In FLAC the controller selects among stereo transforms, fixed/LPC prediction and residual partitions. All candidates must preserve the original integer sample sequence. In MP3 it helps select transient block types, reservoir demand, frequency-band decisions, stereo and gain coupling, and iterative scalefactor adjustment. A third type of decision can retain a current candidate. Neither hold semantics nor code inspection alone proves optimality or general safety.

## 2.3 MP3 control and filter-window evolution

MP3 CBR defines an available frame budget. Short transform windows localize transients; a reservoir, bounded by MPEG-1 Layer III structure, reallocates bits across frames (up to 511 B). Quantization and inverse quantization permit an error measurement within each spectral band. The encoder estimates tone/noise character from spectral flatness and uses a Bark-range masking approximation to compare noise-to-mask ratios. A bounded outer loop (reported maximum six iterations) searches scalefactors with local non-degradation checks. This is an encoder optimization, not a guarantee of improvement in every perceptual metric.

The small-coefficient decision is a trade-off. A common encoder quantizer can be expressed as q = floor(u^(3/4)+c), u≥0; its zero-to-one boundary in powered coordinates is 1-c. Changing c changes which low-level components survive. Long-block detail retention modifies this threshold, but applying the same operation to short blocks can increase pre-echo. The project introduced rate-dependent thresholds, a deterministic six-octave Voss–McCartney-like ternary pink fluctuation generator (six trit states, one pseudorandomly updated on each step according to trailing-zero count; their average is the generated control) and stereo-linked use; the exact 1/f spectrum is not established; these are control-level perturbations around quantization boundaries, not a new external format. Matched white, independent pink, linked pink and fixed controls expose the contribution of fluctuations rather than assuming that 1/f noise is always beneficial.

A feedback variant compares the reconstructed central and lateral detail amplitudes and uses -1/0/+1 for insufficient (below 94%), retained (94–104%) or excessive (above 104%) material. The candidate search checks local MSE, including a conventional threshold alternative. v0.2.4 further adjusted MS/LR hysteresis (reported ±0.05), presence-band bit allocation and a Side allocation weight floor: if Side presence-band energy is at least 0.04 times (Mid energy plus 1e-12), then the Side weight is at least 0.32 times Mid; this is not a guarantee of the final encoded bit ratio, and changed reservoir saving/spending weights (0.55→0.38, 0.65→0.78). These are implementation choices, not mathematical necessities of MP3. The report describes a 1–8 kHz weighting objective; the inspected presence energy uses fixed MDCT line indices 26..209 (roughly that band for 44.1 kHz long blocks). The exact band at other sample rates or short blocks is not established.

The polyphase prototype filter was revised from an early Kaiser-derived window after cross-decoder losses. Established pseudo-QMF filter-bank design is prior work [4]. The report describes an independently designed weighted least-squares (WLS) 511-tap prototype. Final source stores a fixed 256-value half-array, reflecting it into 512 slots with one zero, and applies codec-specific sign/gain transforms. Its commentary also describes a Parks–McClellan/Remez design; the filter-coefficient generator is not included. Consequently its precise optimization provenance, not its existence as a fixed array, remains unresolved. An independent numerical evaluation of the stored symmetric prototype, normalized to DC and using a 1,048,576-point FFT, gave H(pi/64)=0.70729251 and maximum power-complement error approximately 0.000797. Maximum stopband magnitude was -52.95 dB from 1.86 times pi/64 and -97.28 dB from 2.2 times pi/64. Thus attenuation depends on the specified evaluation band. The report's -97.3 dB figure should not be interpreted as applying to every stopband definition; the claimed generation process and ripple remain unreplicated. No legal conclusion of clean-room independence is made by this audit.

# 3. Validation methods

The development report cites rustc 1.63.0 and FFmpeg 5.1.9. The archive's verification script describes eight FLAC interoperability directions (16- or 24-bit, mono or stereo, TRIA→FFmpeg and FFmpeg→TRIA) and twelve MP3 directions (128/192/320 kbps, mono/stereo at 44.1 kHz, both directions). The FLAC requirement is exact decoded PCM equality; container bytes and metadata may differ. In the MP3 verification script, reference and decoded samples are offset-aligned by searching lag 0..2599 for maximal correlation, then SNR is computed over indices 4000..35999. The lag search uses the left channel normalized inner product over reference indices 4000..11999; both channels contribute to SNR, and gain is not corrected by the script. The scripted thresholds are correlation at least 0.95 and SNR at least 18 dB. Those smoke tests are distinct from the report's detailed LAME comparison. The script's specific SNR expression is 

SNR = 10 log10[sum(x[n]^2) / sum((x[n]-y[n+lag])^2)]. (3)

The report's wider comparisons use FFmpeg decoding as the common playback route and nominal equal CBR. Nominal equal CBR does not imply equal file length, because delay, padding, frame rounding and tags differ. Complete commands, aligned sample counts, normalization, LAME version, input fingerprints and encoded byte counts of the separate LAME test corpus are not all preserved in the inspected release. Accordingly the tables below are historical reported comparison values, not independent benchmark measurements under a fully reproducible protocol. A higher waveform SNR means lower squared sample error under the alignment procedure; it does not necessarily mean superior perceived sound or smaller compressed files. 

# 4. Results

## 4.1 Lossless compatibility and throughput

FLAC PCM reconstruction was reported exact in all eight interoperability directions. An independent test after recompiling used 12 FLAC cases (32/44.1/48 kHz × mono/stereo × 16/24-bit) with nonmusical synthetic signals including extrema and short trailing blocks, giving 24/24 exact PCM cross-direction results. MP3 18 cases (same three sample rates × mono/stereo × three CBR rates) gave 36/36 successful cross-decodes and all sample-rate/channel/nominal-bitrate headers matched. With synthetic chirp and sine mixtures of 0.62 s and FFmpeg 7.1.6, TRIA→FFmpeg SNR range 45.2609–47.1345 dB and LAME→TRIA 25.9613–47.1336 dB, after lag search -1057..2600, common 1600-frame central margins and without gain correction. All 36 passed correlation ≥0.95 and SNR ≥18 dB. The two directions are not a same-decoder comparison of encoder quality. The old detailed LAME quality results were not rerun. The original verify_codec.sh was independently rerun and returned ALL PASS (eight FLAC paths, twelve MP3 paths, two Short/Long rate comparisons and metadata/cover checks). The 128 kbps stereo self-test 63.04 dB was reproduced. The report also states Japanese metadata, cover-art recognition and extracted art equality in a prior test. MP3 is inherently lossy, and its cross-decoder correlation/SNR tests are not bit-perfect PCM tests. The latest reported 128 kbps stereo self-test attained 63.04 dB versus 60.81 dB previously; this separate internal test searches lag 0..2500 and excludes edge samples, and is not a LAME score.

| Operation | Historical report ×RT | New Cargo median ×RT | New plain median ×RT |
|---|---:|---:|---:|
| FLAC encode | 90.2 | 60.8 | 64.1 |
| FLAC decode | 347.8 | 220.1 | 299.8 |
| MP3 192 kbps encode | 10.8 | 6.4 | 6.8 |
| MP3 decode (benchmark) | 263.8 | 172.0 | 166.2 |

The factor is audio duration divided by elapsed processing time, not a live audio deadline guarantee. Source inspection shows the benchmark makes a five-second 44.1 kHz stereo 16-bit synthetic PCM input and times encode/decode functions without file I/O. The CLI reads whole files into memory and uses an interleaved i32 PCM buffer, so the PCM alone occupies 1,764,000 B for the five-second input, in addition to data and work buffers. Encoded frames are also buffered. Small executable size therefore does not establish a small working set or a streaming architecture. The independent Cargo/plain measurements are medians of three repeated tests on the same five-second synthetic function benchmark under concurrent test-system load; they differ from the historical report and are not directly comparable across uncontrolled hosts. Historical host details, RSS and cold/warm timing distribution remain unverified. No same-environment LAME throughput benchmark is claimed.

## 4.2 Window revision: a controlled failure and improvement

| Frequency, 320 kbps | v0.2.2 dB | v0.2.3 dB |
|---|---:|---:|
| 80 Hz | 30.21 | 64.39 |
| 110 Hz | 28.86 | 59.41 |
| 220 Hz | 36.38 | 56.82 |
| 440 Hz | 42.08 | 51.48 |
| 689 Hz | 64.44 | 71.98 |
| 1 kHz | 64.04 | 65.77 |
| 2 kHz | 31.34 | 42.54 |
| 5 kHz | 31.05 | 43.27 |
| 10 kHz | 76.51 | 74.10 |

![Reported pointwise cross-decoder SNR before and after window revision.](figures/window.png)

Figure 2. Specific synthetic tests, TRIA to FFmpeg decoding, reported values. Improvement at 80 Hz was 34.18 dB and at 110 Hz 30.55 dB. The change still left a 42–43 dB floor near 2 and 5 kHz and worsened the 10 kHz point. This is not a per-frequency frequency-response graph nor a claim that all low-frequency music improved by 30 dB.

For a separate broadband/air three-region test, v0.2.3 and LAME standard reported full SNR 21.96/21.66, 26.16/25.70, and 32.57/32.37 dB for 128, 192 and 320 kbps. The margins are 0.30, 0.46 and 0.20 dB in that case. In the separate tonal/air case at 320 kbps TRIA scored 43.51 dB and LAME 63.70 dB, the opposite outcome. The 128 kbps short-block intervention reduced pre-echo from -47.37 dB (long only) to -61.08 dB in one test. Earlier three-attack comparisons against LAME favored TRIA at 128 kbps (-53.78 versus -50.45 dB) but not at 192 or 320 kbps.

## 4.3 Five diagnostic sources, 128 kbps

| Synthetic diagnostic source | v0.2.3 dB | v0.2.4 dB | LAME dB | Final difference dB |
|---|---:|---:|---:|---:|
| Layered distorted guitars | 34.23 | 34.95 | 25.26 | +9.69 |
| Cymbal decay | 3.79 | 4.14 | 2.95 | +1.19 |
| Bass and kick | 25.00 | 25.39 | 21.45 | +3.94 |
| Vocal-like breath | 25.50 | 26.40 | 23.28 | +3.12 |
| Hall reverb | 11.33 | 11.40 | 8.14 | +3.26 |

![Reported SNR for five synthetic diagnostics, final TRIA and LAME at nominal 128 kbps.](figures/snr.png)

Figure 3. No music or recorded source audio is distributed. The report also includes one other MIDI-derived case; its waveform SNR was higher for final TRIA (18.37 vs 15.73 dB), but it is excluded from the independently usable five diagnostic figures. The result is five of five synthetic cases and six of six reported cases in the specific development set. The earlier 192 kbps six-case comparison was also reported favorable in aggregate for v0.2.3, not a final v0.2.4 confirmation. These are selected development examples, not an independently sampled corpus; the final revision used feedback from the same material. No statistical generalization follows.

## 4.4 Independent same-decoder comparison (new nonmusical fixtures)

After recompilation, a second check used two one-second synthetic nonmusical signals (fixed tones; chirp plus deterministic noise), FFmpeg 7.1.6 with default libmp3lame and TRIA Cargo release, and decoded both with FFmpeg. Nominal CBR and source were matched; delay was aligned but gain was not corrected. This independently measured table is separate from the historical six musical/diagnostic examples.

| Fixture / kbps | TRIA SNR dB | LAME SNR dB | TRIA bytes | LAME bytes |
|---|---:|---:|---:|---:|
| Tone / 128 | 49.00 | 26.02 | 16,718 | 17,179 |
| Tone / 192 | 49.16 | 30.46 | 25,077 | 25,747 |
| Tone / 320 | 49.17 | 77.19 | 41,795 | 42,884 |
| Chirp-noise / 128 | 20.44 | 18.12 | 16,718 | 17,179 |
| Chirp-noise / 192 | 23.89 | 22.94 | 25,077 | 25,747 |
| Chirp-noise / 320 | 32.09 | 27.43 | 41,795 | 42,884 |

Five of six waveform SNR comparisons favored TRIA; tone at 320 kbps favored LAME strongly. The low-rate tone change is substantially affected by gain (LAME RMS ratio 0.9500/0.9700 at 128/192 versus TRIA 0.9999/1.0000), so this is not necessarily a perceptual or spectral advantage. Correlation of the tone is near unity for both. The files differ in bytes despite same nominal bit rate; delay/padding and metadata conventions can contribute, and these two short fixtures do not establish general compression superiority. Input hashes, actual bytes, lag, correlation, RMS and SNR are retained in independent-quality-results.csv.

## 4.5 Perceptual trade-offs and the second listening pass

The developer's report records two randomized A/B listening passes by one listener at 128 kbps. The second pass categorized two choices for TRIA (vocal-like material and reverb), two ambiguous/preference-dependent cases, and two narrow LAME preferences (distorted guitar and bass/kick). These are not six forced independent ABX trials. This is particularly instructive because the waveform SNR ranking favored TRIA in all six cases. The listener valued location, resolution or transient motion differently than the numerical squared error.

![Reported subjective A/B categories; the second pass is not a formal ABX result.](figures/listening.png)

Figure 4. Categories and counts for the second pass only. Neither participant sample size, repeatability nor statistical significance supports a universal perceptual ranking. Future tests should use a double-blind protocol with held-out sounds, multiple listeners and predefined criteria [5]. No audio is included here.

# 5. Negative results and limitations

Several experiments provide counterexamples to simple claims of universal improvement. With the 0.2.2 feedback active at 128 kbps, whole-band SNR was 26.96 dB versus 28.28 dB when detail retention was disabled, despite some detail metrics improving. LAME's localization error on that case was 0.04 dB/0.4% pan versus TRIA's 1.12 dB/5.3%. At 192 kbps the 0.2.2 feedback raised full SNR 31.63→31.68 but slightly worsened central ILD and pan error 0.18→0.19 dB and 2.0→2.1%, contrary to an all-metric improvement interpretation. Fixed detail threshold at higher rates had previously raised noise and reduced SNR by 1.5–2.4 dB. Applying the long-block threshold and bandwidth extension to short blocks increased pre-echo in another trial (-60.2→-53.6 dB). The isolated filter and listening tests above also contain losses. These show why the competing decisions remain switchable.

The implementation targets MPEG-1 Layer III CBR 128/192/320 kbps at 32/44.1/48 kHz; the detailed cross-verification script exercises 44.1 kHz. MP3 VBR, ABR, MPEG-2/2.5 LSF, free format, mixed-block encoding, scfsi, subblock_gain encoding, full ISO Model 2 psychoacoustics, Layer I/II, MP3 CRC frame verification, and short-block Intensity Stereo are not implemented as a general feature set. FLAC targets 16/24-bit mono/stereo; multi-channel, additional bit depths, encoder variable-block and SEEKTABLE generation are not supported. Section 7 documents additional sampling-rate validation, not a new bit-depth implementation. ID3v2.2 and multiple art items are excluded. Partial decoder features and successful sample tests do not establish complete standard conformance. Exact scope and failure handling require expanded independent corpus tests. 

# 6. Conclusion and reproducibility

The engineering contribution is a compact Rust source distribution whose encoder decisions combine existing codec mathematics with explicit ternary control while preserving conventional compressed file formats. The development results justify further investigation: selected errors were reduced substantially, selected low-bit-rate waveform metrics exceeded the comparator, and the independent Cargo release combines significant functionality at about 610 KiB, and minimal experimental MP3 and FLAC encoder wrappers measure about 434 and 370 KiB respectively. These results do not establish all-purpose superiority over LAME or FLAC, perceptual equivalence, or a universal size across targets or functionality. Generalization requires a preregistered train/tune versus held-out split; controlled bitrate and band-limit settings; default and matched LAME variants; documented raw input, decoder delay, gain and end trimming; duration-aligned waveform and spectral metrics; and listening evaluation of both favorable and unfavorable examples. Extend the independently rebuilt pinned release to further targets, measure source and binary sections separately under identical targets, record exact environment and resource use, and test malformed and unsupported input. The archive's own verifier is relevant for smoke tests but does not cover all of these requirements.

# 7. Separate follow-up: 0.2.4 (CLI r1) and high-resolution FLAC validation

This section is a later maintenance and validation snapshot on 31 December 2026. Sections 1–6 and Figures 1–4 retain the original v0.2.4 research, comparison conditions, and measured values. The Cargo version remains 0.2.4.

## 7.1 Narrow correction and equivalence

The revision modifies only the Rust CLI main.rs help/version handling and the FLAC encoder's same-length vendor string (0.1.7 to 0.2.4). Encoder algorithms, coefficient tables, decision logic and other Rust implementation files are unchanged. Explicit --help and --version return 0; absent and unrecognized commands return 1. Independent builds used official Rust 1.63.0, LLVM 14.0.5, Debian 13 Linux x86-64. The r1 Cargo executable still occupies 625,032 B (610.38 KiB), SHA-256 20fc123b3351aa5e6e38df4c799c532800eb6ae1143c7ab9dcab693a876026b4; plain stripped size still 661,896 B. The r1 Cargo release is dynamically linked to system libraries. Experimental single-purpose encoder sizes belong to the original measurement, not a new distributed executable.

| Regression condition | r1 result |
|---|---:|
| CLI invocation cases | 4/4 expected |
| Upstream FLAC/MP3 external verifier | 8/8 exact FLAC and 12/12 MP3 accepted |
| Original vs r1 FLAC tagged/untagged | 24/24 identical audio frames and PCM |
| Whole FLAC file, untagged | 12/12 identical |
| Whole FLAC file, tagged | 12/12 only vendor changed |
| Old/new FLAC self and FFmpeg PCM | 96/96 exact |
| Original vs r1 MP3 encoding and decode | 18/18 exact between versions |

MP3 is lossy; the last row means the outputs of two versions matched each other, not the source PCM. No new historical LAME, listening or performance superiority claim follows from the maintenance change. The original source and research archive are preserved.

## 7.2 High-resolution FLAC: existing behavior, newly measured

Artificial arithmetic inputs were encoded through the existing implementation without changing its algorithm or adding a feature. Sample-rate/depth/channel coverage: 44.1, 48, 88.2, 96, 176.4 and 192 kHz, 16 or 24 bits, mono or stereo, giving 6 × 2 × 2 = 24 combinations. Each had 4097 frames, except 192 kHz / 24-bit / stereo which used exactly one second (192,000 frames). The three comparisons per case are r1 self-decoding, r1→FFmpeg decoding, and FFmpeg→r1 decoding; all 72/72 PCM comparisons were bit-exact. FFprobe independently confirmed 24/24 rate, depth and channel configurations. This is a separate follow-up matrix from Section 4.1 (32/44.1/48 kHz, 12 cases, 24 directions), not a pooled benchmark.

| New one-second 192 kHz, 24-bit, stereo fixture | Measured |
|---|---:|
| Original PCM payload | 1,152,000 B |
| Input WAV including header | 1,152,044 B |
| r1 FLAC complete file | 844,367 B |
| FFmpeg reference FLAC complete file | 869,480 B |
| r1 file encode wall time | 0.07382 s |
| r1 file decode wall time | 0.020544 s |

![Size comparison for one independent synthetic high-resolution FLAC fixture.](figures/hires.png)

Figure 5. One synthetic fixture only. Comparing actual file sizes including headers, r1 was about 2.89% smaller than the FFmpeg reference on this input. This is not a general FLAC size ranking. Wall-time measurements included one process invocation and file I/O without repeated timing; they are not codec-only throughput or guaranteed realtime operation. The earlier developer report of 679,426 B, 0.064 s encode and 0.016 s decode used different unspecified input, not independently reproduced here.

The valid bit depth of 20 is not a supported native format. Conventional 24-bit PCM whose low four bits equal zero preserves 20 significant bits as 24-bit audio. That is different from reading or writing native 20-bit FLAC. The explicit native-20-bit WAV, WAVE_FORMAT_EXTENSIBLE (20 valid /24 stored) WAV and a structurally valid native-20-bit FLAC were rejected with exit 1 and no output; the latter decoded exactly using FFmpeg and was identified as 20-bit by ffprobe. The six-rate evidence establishes tested conditions, not comprehensive conformance or MP3 compatibility at high sample rates. Full data are in CLI-R1-VALIDATION.md and flac-hires.json, flac-20bit-probe.json and cli-r1-regression.json.

## 7.3 Source provenance and release scope

The inspected standard Huffman codewords are attributed to ISO/IEC 11172-3 Annex B Table B.7; related scalefactor and alias-reduction constants are also present. Exact derivation/acquisition, edition and redistribution entitlement are not independently established. The source-provenance note SOURCE-NOTICE.md documents the open questions, not an expansion or restriction of Apache-2.0 or a legal finding. Interoperability and Kraft/prefix checks confirm behavior rather than grant rights. The publication candidate contains numerical results and authored documents; original codec code and executable release artifacts are separate and public distribution has not been performed. Public release requires the rights/provenance review to be resolved.

# 8. Transcoding, band-limited rate conversion and PCM pipe output (0.2.5–0.2.6)

The original 0.2.4 evaluation and the 0.2.4 CLI-r1 validation in Sections 1–7 remain historical evidence. This section examines later upstream v0.2.5/0.2.6 releases and independent synthetic tests, followed by a separately identified maintenance revision if applicable. No earlier LAME listening or waveform-quality results are reclassified as measurements of the new versions.

## 8.1 Scope of the upstream releases and implementation size

Archive comparison showed that v0.2.4→0.2.5 changed Cargo metadata, lib.rs, main.rs, metadata.rs and added resample.rs. v0.2.5→0.2.6 changed Cargo metadata, lib.rs and main.rs only. The original FLAC/MP3 codec algorithms, N6 and normative codeword tables remained byte-identical. The resampler is shared without changes from 0.2.5 to 0.2.6. The later versions add direct FLAC-to-MP3 transcoding and a PCM-output path, not a novel compression bitstream or general improvement in MP3 sound quality. The 0.2.6 original source ZIP was 97,421 B (21 files, 360,807 B expanded); 15 Rust files total 324,156 B and 8,870 lines.

| Independently measured build | v0.2.4 (CLI r1 same size) | Original v0.2.6 |
|---|---:|---:|
| Unified Cargo release, opt3/LTO/strip | 625,032 B | 682,376 B |
| Plain rustc -O/strip | 661,896 B | 727,432 B |
| Rust source bytes | 298,910 B (original) | 324,156 B |

The new unified Cargo executable is 57,344 B larger than the original 0.2.4 build, about 666.38 KiB in total, including both encoding and decoding paths, tagging, conversion and PCM pipe operations. Rust 1.63.0 (LLVM14.0.5), Debian 13 x86-64 GNU/Linux, zero external Rust crate dependencies, dynamically linked to system libraries. The original 0.2.6 plain binary was independently reproduced at the same byte size and SHA-256 (2e0738840611a4d7a67d140ece31dc3f32c90d5428d4332705287b9ee2fd4923). The prior single-purpose 0.2.4 wrappers are not current-version measurements. No corresponding LAME or FFmpeg executable-size comparison is established.

## 8.2 Functional flow and resampling mathematics

Unlike the original interface that used a separate WAV file, the transcoder can decode FLAC to an in-memory PCM vector, convert sample rate if necessary, and encode standard MP3 without writing a temporary WAV. Tags and picture data can be read and re-emitted in the relevant output format. The original upstream folder mode converts FLAC files in the immediate directory, including uppercase extension, rather than a recursive tree. PCM pipe output writes raw signed little-endian bytes (s16le or s24le) to stdout, with diagnostics on stderr. There are two distinct listening paths: direct decoded/resampled PCM, and an MP3 preview created using the internal encoder and decoder then converted to the requested rate. The latter is lossy.

![Functional path of the 0.2.6 whole-buffer implementation.](figures/codec026-flow.png)

Figure 6. Logical software pipeline, not a physical DAC path or hardware circuit. The sample vectors and raw byte output are held in memory. The output stream is interoperable at the byte interface, but it is not fixed-memory incremental streaming.

The resampler implements normalized weighted interpolation with a band-limited windowed sinc, a well-established DSP technique [7,8]. For output index m, input-domain center t=m·F_in/F_out. With cutoff parameter c=0.916(F_out/F_in) for downsampling and c=0.94 otherwise, let u=c|t-n|, q=u/32. For 0≤u<32 the prototype weights are

h(u) = sinc(u) I0(8.5 sqrt(1-q²)) / I0(8.5),  sinc(u)=sin(pi·u)/(pi·u). (4)

The algorithm uses a 256-times sampled table (8194 f64 entries, 65,552 B) and interpolates adjacent values. The output is the clipped, normalized weighted sum

y[m] = clip( sum_n x[n]h(c|t-n|) / sum_n h(c|t-n|), -1, +1 ). (5)

Only existing in-range input samples within radius 32/c are accumulated. The integer PCM result is rounded to the target depth; output-length rounding is performed according to the rate ratio. At equal rates the PCM is cloned without resampling. This describes the inspected implementation, including floating point, normalization and finite edges; it does not claim a newly invented filter family or complete frequency-response bounds.

## 8.3 Independent functional and audio-output verification

The following are two independently generated one-second artificial signals, not previously released musical recordings. The main build test used a 997 Hz / 7303 Hz / 48 kHz analytic mixture, 192 kHz stereo 24-bit. Original PCM 1,152,000 B (WAV 1,152,044 B), tagged FLAC 741,361 B, self/cross-decode original PCM exact in all three directions. One process-inclusive run: encode 0.10746 s, decode 0.044609 s. The independent reviewer used a different 1 kHz + 48 kHz 192 kHz stereo 24-bit artificial mixture, obtained tagged FLAC 829,948 B, and independently verified PCM exactness. The sizes are not alternative encoders compared on the same signal; do not compare them as compression efficiency.

In the main test, direct FLAC→MP3 at 192 kbps generated 25,306 B, recognized as 44.1 kHz stereo 192 kbps by ffprobe. Text tags and a one-pixel synthetic PNG cover were retained; invoking the alternative encode-mp3 interface produced identical bytes. A title override retained the other tested metadata and image. The folder test converted two FLAC files including an uppercase extension and ignored the non-FLAC input. In the reviewer's separate signal, the 128 kbps output was 16,901 B; inherited tags and image matched, alternative call gave identical encoded bytes. Transcoding is not lossless, and tests did not use physical audio output hardware.

| Output of one-second input (48 kHz where noted) | Frames | PCM bytes |
|---|---:|---:|
| Native 192 kHz / s24le stereo | 192,000 | 1,152,000 |
| Direct 48 kHz / s24le stereo | 48,000 | 288,000 |
| Direct 48 kHz / s16le stereo | 48,000 | 192,000 |
| MP3 128 kbps preview, 48 kHz / s16le | 50,155 | 200,620 |
| MP3 128 kbps preview, 48 kHz / s24le | 50,155 | 300,930 |

Native PCM was exactly the original samples. Resampled s24le matched the separately generated decode-flac --rate WAV PCM, and s16le matched rounded/clamped depth conversion. Both direct and preview raw bytes were received using the matching FFmpeg raw format/rate/channel specification with exact received output bytes. This is byte-interface equality, not lossless restoration after sample-rate conversion. The MP3 preview produces 50,155 frames, approximately 1.044896 s at 48 kHz (2,155 additional frames, about 44.9 ms). Delay/padding are not removed: gapless playback is not established. For s24le preview the 16-bit decoded PCM is shifted left eight bits; output storage width does not create 24-bit source-equivalent precision. A native 20-bit FLAC with valid CRC/MD5 and exact independent FFmpeg output was rejected with exit 1 and no output. Native depth gates remain 16/24 bits. WAV extensible is not supported. Twenty significant bits in a PCM24 container are a distinct supported representation, not native 20-bit.

The development self-test anti-alias signal was independently reproduced via CLI: 192 kHz (1 kHz + 48 kHz) → 44.1 kHz, left channel, central indices 2000..41999, compared with ideal 1 kHz waveform, **103.971403 dB** SNR. At 48 kHz output with central indices 2000..45999 the same procedure gave **100.326949 dB**. The values are particular reference-waveform SNR, not minimum attenuation over every stopband. Sampled 48 kHz conversion RMS gains demonstrate frequency dependence: 1 kHz -0.0025 dB, 21.8 kHz -4.2653, 23 kHz -25.8554, 24.1 kHz -107.1791, 25.5 kHz -95.1052, 38.1 kHz -111.3828, 48.017 kHz -114.6216, 72 kHz -123.4223 dB. Passband edge loss and phase remain relevant. No global >85 dB response guarantee or audible superiority follows.

## 8.4 Duration-dependent memory and first-byte latency

stream-pcm reads the entire file, decodes to PCM, constructs complete resampling and output vectors, then writes all bytes. For the 1-second 192 kHz stereo to 48 kHz example, simultaneous array-size accounting includes input i32 PCM 1,536,000 B, input f64 planes 3,072,000 B, output f64 planes 768,000 B, up to 384,000 B i32 output, and 65,552 B kernel, plus other buffers and compressed data. These are allocations, not total RAM.

The independent Linux probe sampled post-exec process VmHWM every 2 ms. These are observed lower bounds on actual process peak and exclude potentially inherited pre-exec parent measurements. Three runs at one second, one run at five seconds; time to first byte includes program start and file I/O. The table reports observed memory range or single result and median (1 s) or single (5 s) times.

| Input / mode | Observed peak KiB | First byte (s) | Total (s) |
|---|---:|---:|---:|
| 1 s direct | 8056–8124 | 0.11157 | 0.11255 |
| 1 s MP3 preview | 7996–8060 | 0.47984 | 0.48025 |
| 5 s direct | 33900 | 0.52494 | 0.52982 |
| 5 s MP3 preview | 33352 | 2.39588 | 2.39859 |

![Input-duration dependent observed memory and time to first byte.](figures/codec026-memory.png)

Figure 7. These are two finite duration points, not a continuous extrapolation or bound. For 5-second input the observed memory is about 33 MiB and first output arrived almost at completion. The present pipe-capable design is whole-file processing with length-dependent RAM and startup latency, not real-time streaming or a small fixed-memory audio buffer. Physical DAC/Android hardware, audio deadline misses and long inputs are untested.

The original 0.2.6 upstream self-tests and unmodified verify_codec.sh passed (including external 8 FLAC exact-PCM and 12 MP3 threshold checks with FFmpeg 7.1.6). The 5-second 44.1 kHz stereo16 function benchmark reported independently MP3 encode/decode 6.4x/156.7x and FLAC 50.0x/278.9x audio-time rate for the plain build; not file I/O, device deadlines or matched-hardware LAME comparison. The v0.2.6 upstream CLI usage banner shows 0.2.6 but explicit --help/--version were unrecognized (exit 1), FLAC metadata vendor was still 0.1.7; these were inherited issues despite the separate earlier 0.2.4 CLI-r1 revision. Subsequent narrow maintenance is described separately below.

## 8.5 CLI r1 maintenance and final measured sizes

A new r1 for the 0.2.6 source changes only two Rust files: main.rs adds correct explicit help/version handling and revision display, while flac/encoder.rs replaces the same-length vendor string 0.1.7 with 0.2.6. Cargo version remains 0.2.6. All codec algorithms, rate conversion, buffering structure and tables remain unchanged; existing-output overwrite and immediate-directory batch semantics remain unchanged, and collision/overwrite protection is not newly provided. Use fresh output paths in trials.

The final r1 Rust source total was 324,517 B (361 B above the original 0.2.6). Cargo r1 remains 682,376 B, SHA256 ddae57741753082ea2edd3dd9f0475dddd0e63c3ac4f02176fd02540e215c710; separately rebuilt plain r1 remains 727,432 B, SHA256 b4323ce7f70228f1fe2792e251e6aeca2de8079f9cc45d4e6da4dd4f4ac8ccca. Original 0.2.4 and current version are different program capabilities; comparing sizes does not measure RAM or the encoder alone.

![Independently measured unified build sizes across versions.](figures/codec026-size.png)

Figure 8. Unified stripped Cargo and plain rustc executable sizes in bytes (decimal KB axis). The original v0.2.4 CLI-r1 and v0.2.6 CLI-r1 maintenance changes retain the respective sizes of their base versions.

The main r1 regression on the same artificial 192 kHz/24-bit stereo input as the original main build test restored all 1,152,000 PCM bytes on three self/cross paths. Untagged FLAC whole-file bytes matched; tagged FLAC frame bytes (741,048 B) matched and only vendor changed, other text tags and PNG matching. Direct FLAC→MP3 128/192/320 kbps output sizes 16,947/25,306/42,024 B were each exactly equal before and after r1, and the corresponding self/FFmpeg decoded outputs matched. Tag override and two-file batch outputs were equal as well. All five raw paths in Section 8.3 were byte-identical before and after r1 (including the extra 50,155-frame preview and its shifted 16-bit values). The independent reviewer additionally checked 12 cases for each of the r1 Cargo and independent plain builds: correct CLI exits/stdout, vendor-only tagged FLAC change with exact FFmpeg PCM, direct MP3 128/320, 3 rates ×2 depths raw output, two preview depths, --rate WAV and rate0 rejection. The small artificial-signal functional regression is not general conformance. No new 1-second/5-second memory or latency ranking is claimed; Section 8.4 remains the observed base 0.2.6 behavior, not a repeat measurement on r1. The self-test again reproduced the 103.97 dB and 50,155-frame cases; the upstream verification script also completed with all eight FLAC and twelve MP3 external checks, short/long pre-echo and metadata/picture tests passed. See 026-VALIDATION.md, 026-r1-main-features.json and 026-r1-independent-cargo.json / 026-r1-independent-plain.json.

No third-party audio or MIDI is included. The acquisition and redistribution entitlement of standard tables and the derivation of the original filter remain unverified; SOURCE-NOTICE.md remains applicable. The source and built executables are separate from this document-only research candidate. Public release has not been performed. The original 0.2.4 LAME quality and subjective comparisons are not new 0.2.6 results.

# References

[1] M. Q. C. van Beurden and A. Weaver, Free Lossless Audio Codec (FLAC), RFC 9639, 2024. https://www.rfc-editor.org/rfc/rfc9639.html

[2] ISO/IEC 11172-3:1993, Information technology — Coding of moving pictures and associated audio for digital storage media at up to about 1.5 Mbit/s — Part 3: Audio. Official catalogue: https://www.iso.org/standard/22412.html

[3] LAME project, official documentation and software. https://lame.sourceforge.io/ ; FFmpeg project documentation: https://ffmpeg.org/documentation.html

[4] C. D. Creusere and S. K. Mitra, A simple method for designing high-quality prototype filters for M-band pseudo QMF banks, IEEE Transactions on Signal Processing, 43(4), 1995. https://doi.org/10.1109/78.376856

[5] ITU-R BS.1116-3, Methods for the subjective assessment of small impairments in audio systems, 2015. https://www.itu.int/rec/R-REC-BS.1116-3-201502-I/en

[6] TRIA-Codec-RS development summary, v0.1.0–v0.2.4 (2026-12-31), internal versioned report, and frozen v0.2.4 source release. See EVIDENCE.md. The original software is not distributed within this publication package.

[7] J. O. Smith III and P. Gossett, A flexible sampling-rate conversion method, ICASSP, 1984. https://doi.org/10.1109/ICASSP.1984.1172555

[8] J. F. Kaiser and R. W. Schafer, On the use of the I0-sinh window for spectrum analysis, IEEE Transactions on Acoustics, Speech, and Signal Processing, 28(1), 1980. https://doi.org/10.1109/TASSP.1980.1163349

[9] TRIA-Codec-RS v0.2.5 and v0.2.6 upstream source and independent build/feature-test records, 2026-12-31. See EVIDENCE.md and 026-VALIDATION.md.

# Attribution, availability and rights

DAI0654-TRIA directed the research and retained final decisions. GPT, Gemini and MUSE were used throughout TRIA development; this codec was implemented and reported by Gemini, with Dots assisting independent record/source audit, numerical checks, this paper, translation and figures. Internal AI review is not external peer review. Figure generation uses Matplotlib; it is not claimed to be produced by TRIA. The publication package includes selected non-audio numerical summaries, document and plot sources, not original code, model weights, private design records, recordings or MIDI. Original author-controlled text, diagrams and data summaries are offered under Apache-2.0 to the extent of rights held; third-party standards, software, papers, datasets and trademarks retain their terms.
