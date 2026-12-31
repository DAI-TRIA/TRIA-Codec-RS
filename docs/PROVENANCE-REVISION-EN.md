# TRIA Codec RS 0.2.6 — WLS window and provenance revision

**DAI0654-TRIA · 31 December 2026 · Technical research addendum**

This accompanies the earlier 0.2.6 CLI-r1 paper and illustrated introduction. Those documents retain the measurements of their actual source revisions; they do not describe the new coefficient values. “Public-ready” is the upstream archive label, not legal certification.

## Why this revision was made

The development report recorded an improved MP3 prototype window from 0.2.3 onward, but inspection found its original generation script was not preserved and some source comments described older methods. Its exact reconstruction was not independently demonstrated. Gemini supplied a self-contained weighted-least-squares (WLS) generator and newly generated coefficient table for the new public-ready candidate. This does not reconstruct the old table exactly: all 256 stored values changed. The previous two CLI-r1 maintenance changes (help/version and FLAC vendor string) are separate, and were carried forward.

## Source declaration and independent reconstruction

The developer states that MPEG-1 Layer III interoperability constants were written using AI parametric knowledge, rather than copied from a licensed standards PDF or an existing codec implementation. This is the developer's account, not proof of the historical acquisition path or a grant of rights. Prefix-code checks and cross-decoder tests establish functional behavior, not origin or copyright status.

The new tools/generate_wls_window.py constructs a symmetric 511-tap type-I FIR prototype from MP3 subband geometry, weighted frequency constraints and alias-reduction ratios. The generator embeds no copy of the 256 output coefficients. NumPy solves the weighted least-squares problem min_h ||W(Ah−b)||². The half-window is mirrored into the implementation.

An independent audit ran Python 3.12.16 and NumPy 2.3.5, OpenBLAS thread counts 1 and 2, reproducing the developer's verification. Maximum difference from the stored table: 4.751 × 10⁻¹⁵, below tolerance 10⁻¹¹. A separately solved SVD least-squares system gave 5.178 × 10⁻¹⁵; rank 256 and weighted-system condition number about 45.393. This is reproducibility within floating-point tolerance, not bit-for-bit equality of unrounded floating-point values.

## Independent comparison of old and regenerated windows

Identical FFT grid of 1,048,576 points, DC-normalized prototype response, fc=π/64 radians/sample. These are response characteristics, not end-to-end MP3 signal quality.

| Metric | Old stored coefficients | New coefficients |
|---|---:|---:|
| Maximum passband amplitude deviation, 0–0.4fc | 0.000784152 | 0.000724143 |
| Maximum power complement error | 0.000796609 | 0.000918048 |
| Peak stopband level, ≥2.0fc | −81.10124 dB | −78.95779 dB |
| Peak stopband level, ≥2.2fc | −97.27760 dB | −98.29244 dB |

All 256 stored values differ; maximum absolute coefficient change 1.114159 × 10⁻⁶, relative L2 change 9.961 × 10⁻⁵. Some metrics improved, others worsened. The generator's different response grid gives passband deviation 0.0007029. The first alias-ratio target (i=0; nominal 0.6) was not an active constraint; regenerated value is about 0.8179. No uniform improvement is implied.

## Interpretation and scope

The prior papers' SNR tables, LAME comparisons, listening notes, size and timing measurements are not automatically transferable to the regenerated-window candidate. The prior FLAC-only research is distinct from the MP3 window revision. New end-to-end tests use the new binary and are identified by revision.

This research uses GPT, Gemini, MUSE and Dots in development and verification. Internal AI-assisted verification is not external peer review. The author's original text and self-authored code are offered under Apache-2.0 where the relevant rights permit; third-party material remains subject to its own terms. Technical provenance does not resolve every standard-table copyright or patent question. No legal warranty, standards certification, perceptual superiority or universal compatibility is asserted.

References: ISO/IEC 11172-3:1993 (https://www.iso.org/standard/22412.html); ISO copyright policy (https://www.iso.org/copyright.html); IETF RFC 9639 (https://www.rfc-editor.org/rfc/rfc9639.html); IETF RFC 1321 (https://www.rfc-editor.org/rfc/rfc1321.html). The earlier papers retain their filter-bank references.

## Build and new measurements

The candidate was rebuilt with Rust/Cargo 1.63.0, GNU/Linux x86-64. The optimized stripped Cargo executable is 682,376 bytes (666.38 KiB), the same length as the earlier 0.2.6 CLI-r1 executable but different contents (SHA-256 59c4369a1f982f3cd699dc24d3d506f86540584fb36ea498759a558d274b661f). Plain rustc -O/strip gives 727,432 bytes. The upstream source ZIP is 103,973 bytes; executable size is not installation or memory footprint. The binary dynamically links system libraries; external Rust crates are absent.

All built-in self-tests passed. The historical self-test and the new window's results are distinguishable:

| MP3 stereo self-test | Old 0.2.6 CLI-r1 | New WLS + CLI-r1 |
|---|---:|---:|
| 128 kbps SNR | 63.04 dB | 62.89 dB |
| 192 kbps SNR | 71.34 dB | 70.14 dB |
| 320 kbps SNR | 72.33 dB | 70.86 dB |

These are own-encoder/own-decoder synthetic test results; the new values are slightly lower. The 192 kHz / 24-bit downsampling test still reports 103.97 dB against the same special synthetic reference, and the MP3-preview path still produces 50,155 frames at 48 kHz from the specified one-second input. Neither establishes a general alias floor, 24-bit MP3 precision, gapless playback or hardware real-time performance.

A separate one-second 192 kHz stereo 24-bit analytical mixture (997, 7,303 and 48,000 Hz) gave bit-identical tagged and untagged FLAC, and identical native and direct-resampled PCM across old/new candidate builds. MP3 at 128/192/320 kbps had the same file lengths (16,947 / 25,306 / 42,024 B) but different bytes and decoded PCM, as expected from a changed filter. FFmpeg decoded all three. The MP3-preview output also changes numerically. Downsampling is not original PCM preservation; no broad new listening or music corpus comparison has been performed.

The bundled verification script completed successfully with FFmpeg 7.1.6: 8 bidirectional FLAC checks (four channel/bit-depth combinations in two directions) with exact PCM; 12 MP3 cross-decoding checks (44.1 kHz, 128/192/320 kbps, mono/stereo, two directions); two pre-echo checks; two metadata/cover checks. New stereo TRIA→FFmpeg SNR was 48.73/48.87/48.89 dB and LAME→TRIA 26.01/30.41/48.88 dB at the three rates in that script. They compare different cross-decoding directions; not an isolated same-decoder LAME quality contest. Pre-echo was −61.11 vs −49.64 dB at 128 kbps and −58.06 vs −54.35 dB at 192 kbps (short versus long-only). The separate FLAC suite gave 24 conditions (44.1/48/88.2/96/176.4/192 kHz, 16/24 bits, mono/stereo), 72/72 exact PCM comparisons. A PCM24 container with 20 effective bits was supported, native 20-bit FLAC and extensible WAV input remained rejected.
