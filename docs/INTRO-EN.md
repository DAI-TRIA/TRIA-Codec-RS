---
title: "A small audio codec for two standard formats"
subtitle: "TRIA-Codec-RS 0.2.4–0.2.6 | Illustrated introduction"
author: "DAI0654-TRIA"
date: "31 December 2026"
---
# At a glance: 0.2.6 (CLI r1)

The latest independently measured unified Linux executable is **682,376 B (about 666 KiB)**, including both codecs and direct conversion/PCM output; 0.2.4 was 625,032 B. CLI r1 corrected help/version and FLAC vendor only, with identical tested audio results and no executable-size increase from upstream 0.2.6. The earlier encoder-only and LAME quality measurements below are historical 0.2.4 results.

# What was actually built?

A Rust implementation of two familiar audio formats, FLAC (lossless) and MP3 (lossy), with encoding and decoding for both. It does not need to launch FFmpeg to encode sound. A regular compatible player can decode its supported output; the development tests checked this with FFmpeg. No original recording or large learned model is required inside the codec.

The MP3 encoder decides which spectral information to keep under a limited bit budget. Instead of a single yes/no choice, some controls use three values: decrease, hold, increase. Several ternary digits can express a larger signed priority. It also distinguishes short transients from sustained sound and uses feedback from reconstructed coefficients to choose candidates. This is a different way of making encoding decisions, not a new MP3 file format.

# How small was the original v0.2.4 encoder?

![Source sizes, full CLI builds and minimal encoder wrappers.](figures/size.png)

- **MP3 encoder-only research executable: 444,808 bytes (434 KiB)**, independently built.
- **FLAC encoder-only research executable: 379,272 bytes (370 KiB)**, independently built.
- MP3 encoder implementation file: **85,541 bytes**, approximately 85.5 KB.
- FLAC encoder implementation file: **25,794 bytes**, approximately 25.8 KB.
- Both encoder implementation files together: 111,335 bytes. Shared tables and functions are separate.
- Complete Rust source: 298,910 bytes; complete source ZIP: **91,524 bytes**.
- Independent full Cargo release: **625,032 bytes (610 KiB)**; plain rustc stripped full CLI: 661,896 bytes. The earlier developer-reported CLI was 682,376 B. Both full builds combine both encoders, both decoders, tagging, WAV helpers, tests and CLI.

The minimal single-purpose front ends were compiled with the same library API (Rust 1.63 x86-64 Linux, -O/strip); they omit the full CLI and are research probes, not separately released software. Source lengths and ZIP were directly checked. The full CLI uses system shared libraries. The two wrappers produced identical encoding/decoding outputs to the full CLI on one mathematical signal. There is no measured equal-function LAME binary-size comparison. Runtime memory is another measure: the current CLI buffers audio, rather than maintaining a tiny fixed streaming workspace.

# How well did it work?

Independent recompilation and tests: FLAC 16/24-bit mono/stereo at 32/44.1/48 kHz restored PCM exactly in 24 of 24 cross-implementation paths. MP3 36 of 36 cross-decode paths ran successfully for the three supported CBR rates and sample rates. These short artificial signals are not listening tests. MP3 cannot restore the original waveform exactly, because it is lossy.

![Five diagnostic waveforms compared at the same nominal 128 kbps.](figures/snr.png)

In five synthetic diagnostic tests, the final encoder had higher waveform SNR than LAME. The largest gap was 9.69 dB on a distorted-guitar diagnostic source. A higher SNR means lower measured waveform error under the evaluation procedure. It does not necessarily mean listeners will prefer the sound; the comparisons are on the development set and have not yet been independently rerun. Equal nominal bitrate does not establish identical file length. In a new independent comparison on two one-second artificial signals and the same FFmpeg decoder, TRIA had higher SNR in five of six tests; LAME won the 320 kbps tone (77.19 vs 49.17 dB). The comparison used no gain correction, so level differences influence SNR. These new results are separate from the historical chart above.

![Specific tone test before and after revising the filter window.](figures/window.png)

A low-frequency problem was substantially reduced in two specific tests: 80 Hz rose from 30.21 to 64.39 dB; 110 Hz from 28.86 to 59.41 dB. The 10 kHz example became slightly worse. A different 320 kbps tonal experiment favored LAME 63.70 vs TRIA 43.51 dB. These are genuine limits, not results to omit.

# What did the listener think?

![The second randomized A/B listening pass: two TRIA preferences, two ambiguous or preference-dependent, two narrow LAME preferences.](figures/listening.png)

The report's second 128 kbps listening session with one listener was mixed. It illustrates why waveform numbers alone are inadequate. A statistically meaningful held-out, double-blind ABX test has not yet been conducted.

Reported benchmark throughput in audio-duration multiples: MP3 192 kbps encode 10.8×, decode 263.8×; FLAC encode 90.2×, decode 347.8×. Independent Cargo retest median (three runs, concurrent system load): MP3 encode/decode 6.4×/172.0×; FLAC 60.8×/220.1×. These are offline function timings, not hardware real-time guarantees or speed comparisons with LAME.

# New check: high-resolution FLAC, without making the program larger

CLI r1 fixes the help/version display and FLAC vendor string. The encoding algorithms and tables did not change. Independent regression confirms the same audio outputs; the full Cargo executable remains **625,032 B**. Original measurements above remain historical.

Six rates (44.1 / 48 / 88.2 / 96 / 176.4 / 192 kHz), both 16/24-bit depths and mono/stereo were tested: **24 conditions, all 72 PCM comparisons exact**, and 24/24 settings independently recognized. This is FLAC testing; MP3's supported sample rates did not expand.

![One-second artificial 192 kHz/24-bit stereo PCM and measured FLAC file sizes.](figures/hires.png)

The new one-second arithmetic signal at 192 kHz/24-bit/stereo has 1,152,000 B PCM (input WAV 1,152,044 B). TRIA's complete FLAC is 844,367 B and FFmpeg's reference is 869,480 B. TRIA encoded in 0.07382 s and decoded in 0.020544 s, once with program start and file I/O included. All PCM reconstructed exactly. This is one input, not evidence of universal superiority and not the developer's earlier different high-resolution test.

**Native 20-bit is not supported.** A 24-bit file containing 20 significant bits is treated as 24-bit. Native 20-bit WAV/FLAC and WAVE_FORMAT_EXTENSIBLE with 20 valid bits are rejected. For the full conditions see CLI-R1-VALIDATION.md.

# What can the new v0.2.6 do?

Independent compilation of the complete upstream v0.2.6 CLI (Rust 1.63/Linux x86-64) measured **682,376 B, about 666 KiB**. That is 57,344 B more than the old 625,032 B executable, and still includes both encoders, both decoders, tagging, conversion and the raw PCM pipe. Final CLI r1 retains the same 682,376 B and independently tested audio equality; old and new output paths matched, except the corrected FLAC vendor string. This is binary size, not RAM or audio-file size.

![File conversion and PCM pipe pathways.](figures/codec026-flow.png)

Now a FLAC can be converted directly to a standard MP3 without first writing a WAV. The text tags and synthetic cover image survived the independent test; batch conversion also worked on two test FLACs. The hifi source can be converted to a supported playback rate. One second 192 kHz stereo PCM decoded directly at 48 kHz yields 48,000 frames, 288,000 B at 24-bit or 192,000 B at 16-bit. At native rate it restores the original PCM exactly; resampling is not lossless.

The independent anti-alias check measured 103.97 dB SNR at 44.1 kHz and 100.33 dB at 48 kHz against a pure 1 kHz reference (left channel, selected central interval of a particular 1 kHz+48 kHz input). Those numbers are not a guaranteed minimum filter attenuation over every frequency.

A special MP3 preview route gave 50,155 frames (about 1.045 seconds) from the one-second input, including extra delay/padding. Its 24-bit output is an expanded 16-bit result, not new 24-bit detail. Native 20-bit remains unsupported. Physical DAC playback and gapless playback are not verified.

# Why the pipe is not yet real-time streaming

![Measured memory and time to first byte for one- and five-second synthetic files.](figures/codec026-memory.png)

The raw PCM pipe has been verified using FFmpeg as receiver. But the program decodes and converts the entire file before sending bytes. Post-exec measured memory was about 8 MiB for a one-second input and about 33 MiB for a five-second input, and five-second MP3 preview first output arrived after about 2.40 seconds (one Linux run). The exact memory peak could be higher than sampled. This is not a fixed-memory or realtime device guarantee. Native PCM restoration, rate conversion and MP3 preview have different fidelity properties. All new tests used artificial nonmusical signals; they do not rerun the older LAME quality comparisons.

![Unified executable measurements for the original and new releases.](figures/codec026-size.png)

This is the full program size, not the old measurement-only encoder wrappers. No equal-function LAME/FFmpeg binary-size comparison was performed. Existing-output overwrite and immediate-directory-only batch semantics are unchanged; use a fresh output path. The separate 026-VALIDATION.md records the independent r1 regression, including help/version, exact FLAC restoration and output bytes matching the base 0.2.6 format operations.

# Next steps

Extend the independent rebuild to further platforms and broaden codec comparisons, pin bitrate/actual bytes, test different sounds and listeners, measure memory usage and expand unsupported formats. More technical data, definitions, limitations and source references are in PAPER-EN.md. Figures are ordinary numerical plots, not produced by a restored TRIA drawing engine.

Created with extensive AI assistance: Gemini implemented and reported the codec; Dots checked its archive/source and prepared the explanation and figures under DAI0654-TRIA's direction. Research evidence does not equal external peer review. Original author-controlled material: Apache-2.0. Third-party materials retain their own terms. Standard Huffman and related constant-table provenance and redistribution rights are unresolved (SOURCE-NOTICE.md); public distribution has not been performed. No audio, source codec code or private implementation is distributed with this note.
