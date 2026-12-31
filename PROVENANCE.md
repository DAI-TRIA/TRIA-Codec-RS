# Provenance, Reported Clean-Room Design, and Licensing Notes (`tria_codec`)

This document records the developer-reported origin of the listed numerical tables, filter coefficients, and
protocol constants in `TRIA-Codec-RS` (`tria_codec`) so that reviewers and downstream
users can independently audit the repository before redistribution or integration.

> **Note:** This document is a technical provenance record, not legal advice. Patent
> status and copyright over standards documents are separate legal issues; downstream
> distributors remain responsible for their own legal review (see also
> [ISO Copyright Policy](https://www.iso.org/copyright.html)). Independent numerical and interoperability checks are not an audit of all training data or a legal clean-room/redistribution certification.

## 1. Developer-reported clean-room boundary

- **Zero external Rust crates**, zero C/FFI bindings, `#![forbid(unsafe_code)]`.
- The developer reports that no source code, header files, lookup arrays, or comments were copied from LAME
  (LGPL), FFmpeg (LGPL/GPL), `libFLAC` (BSD), ISO/IEC reference software (`dist10`),
  `minimp3`, `symphonia`, or any other third-party codec implementation.

## 2. Normative Standard Tables (MPEG-1 Layer III, FLAC, MD5)

### 2.1 MP3 Huffman Tables (`src/mp3/huffman.rs`) and Normative Constants (`src/mp3/tables.rs`)

- **Items covered**:
  - `src/mp3/huffman.rs`: `HUFF_META`, `COUNT1_A`, `T01`–`T24` (32 `big_values` tables /
    15 unique base tables + `linbits`, plus `count1` quad tables A and B, corresponding
    to ISO/IEC 11172-3:1993 Annex B, Table B.7).
  - `src/mp3/tables.rs`: `BITRATES_MPEG1_L3`, `SAMPLE_RATES_MPEG1`, `SLEN1_TABLE`,
    `SLEN2_TABLE` (Table B.4), `PRETAB` (Table B.6), `SFB_LONG`, `SFB_SHORT` (Table B.8),
    and the 8 alias-reduction butterfly ratios `ALIAS_CI` (Table B.9).
- **Developer-reported acquisition path**:
  - These tables were **not** copied from a licensed PDF copy of ISO/IEC 11172-3 and
    were **not** extracted from LAME, FFmpeg, or ISO `dist10` source files.
  - During clean-room development, they were written from **AI parametric knowledge** of
    the MPEG-1 Layer III (ISO/IEC 11172-3:1993) bitstream specification into original
    Rust data structures (`CodeEntry`, `HuffTableMeta`).
  - Because parametric recall alone is not a primary citation, selected behavior was
    checked by:
    1. Mathematical self-checks (`verify_all_huffman_tables` in `self-test`: exact Kraft
       sum `== 1.0` and strict prefix-free property for all 16 tables).
    2. Bidirectional bitstream interoperability against `ffmpeg` (`Ours -> ffmpeg` and
       `LAME -> Ours` at 128/192/320 kbps, mono and stereo, verified in `verify_codec.sh`).
- **Patents vs. Copyright (basis recorded, no legal warranty claimed)**:
  - **Patents**: The historical termination of the MP3 licensing program in April 2017 is reported by the developer; FLAC is described in RFC 9639. This record is not an independent patent-status or jurisdictional clearance.
  - **Copyright**: ISO retains copyright over the text, layout, and reference software of
    its standards documents (https://www.iso.org/copyright.html). In `tria_codec`, only the
    minimal normative bitstream interoperability values required to parse/emit valid MP3
    frames are represented in original Rust structs, which the developer describes as implemented without copying ISO prose, table formatting, or reference C code. The redistribution entitlement for normative numerical values has not been independently established. The 512-tap floating-point filterbank window
    (ISO/IEC 11172-3 Table B.3) is **not used at all** (see Section 3).

### 2.2 FLAC, CRC, MD5, and Resampler

- **FLAC (`src/flac/`)**: Clean-room Rust implementation of the public FLAC bitstream
  format (IETF RFC 9639 / Xiph.org FLAC specification): STREAMINFO, Vorbis Comment,
  PICTURE block, CRC-8 (`0x07`), CRC-16 (`0x8005`), FIXED/LPC predictors, Rice coding.
- **MD5 (`src/bitstream.rs`)**: IETF RFC 1321 public specification; constants `K[i]` are
  the standard mathematical values `floor(2^32 * |sin(i + 1)|)`.
- **Band-Limited Resampler (`src/resample.rs`)**: Analytic Kaiser-windowed sinc filter
  (`beta = 8.5`, 32 half-zero-crossings, `I0` Bessel series) computed at runtime; no
  external coefficient tables.
- **TRIA N6 / Multi-Beat Ternary Control (`src/n6.rs`)**: Original work of DAI0654-TRIA.

## 3. Regenerated 511-Tap WLS Pseudo-QMF Window (`WLS_PROTO_HALF`)

ISO/IEC 11172-3 Annex B Table B.3 (the standard 512-tap polyphase filterbank window) is
**not used** in `tria_codec`. Instead, `WLS_PROTO_HALF` (`src/mp3/tables.rs`) is a
511-tap Type-I symmetric FIR prototype (`h[0] = 0`, `h[512 - n] = h[n]`)
computed via Weighted Least-Squares (WLS) solely from:
1. MP3 polyphase geometry (`M = 32` subbands, `L = 511`, `fc = pi / 64`).
2. MDCT alias-reduction butterfly ratios `c_1..c_7` (`ALIAS_CI[1..8]`).

### 3.1 Developer-reported reconstruction history

- In exploratory releases `v0.2.3`–`v0.2.6 (initial)`, `WLS_PROTO_HALF` was produced by an
  unarchived inline Python WLS script during interactive benchmarking (and stale
  `Kaiser`/`Remez` comments from earlier prototypes had remained in `src/mp3/tables.rs`).
- Prior to public release, a deterministic, self-contained generator script
  **`tools/generate_wls_window.py`** was reconstructed and committed to this repository,
  and **`WLS_PROTO_HALF` in `src/mp3/tables.rs` was regenerated directly from it** so the array can be reproduced numerically within the documented absolute tolerance of 1e-11. This is not bit-for-bit floating-point identity; platform BLAS, rounding and decimal formatting may differ. The regenerated 256 coefficients differ from the initial v0.2.6 coefficients.

### 3.2 Independent Verification Command & Recorded Output

```bash
python3 tools/generate_wls_window.py --verify src/mp3/tables.rs
```

Original developer-reported output (Python 3 + NumPy), independently reproduced to the stated tolerance; the final line is interpreted as a numerical-tolerance check:

```text
H(0)                    : 1.000000000000
h[256]                  : 1.794443840383e-02
Passband ripple <=0.4fc : 7.029e-04
Power-comp max error    : 9.180e-04
Stopband >= 2.0*fc      : -78.96 dB
Stopband >= 2.2*fc      : -98.29 dB
Butterfly ratios |H(fc+dw)/H(fc-dw)| vs |c_i|:
  i=0: generated=0.8179  |c_i|=0.6000  diff=+0.2179
  i=1: generated=0.5340  |c_i|=0.5350  diff=-0.0010
  i=2: generated=0.3309  |c_i|=0.3300  diff=+0.0009
  i=3: generated=0.1878  |c_i|=0.1850  diff=+0.0028
  i=4: generated=0.0940  |c_i|=0.0950  diff=-0.0010
  i=5: generated=0.0399  |c_i|=0.0410  diff=-0.0011
  i=6: generated=0.0137  |c_i|=0.0142  diff=-0.0005
  i=7: generated=0.0035  |c_i|=0.0037  diff=-0.0002
Verify against src/mp3/tables.rs: max_abs_diff = 4.751e-15
[PASS] numerical match (<= 1e-11; original script used the word "exact")
```

The generator constrains alias-ratio indices 1–7, not index 0; the i=0 mismatch above is real and not included in the constrained target list. The 2.0fc and 2.2fc stopband values are different measurement domains. The table is a regenerated prototype, not the historic original coefficient array. See [independent validation](docs/WLS-REGENERATION-VALIDATION.md).
