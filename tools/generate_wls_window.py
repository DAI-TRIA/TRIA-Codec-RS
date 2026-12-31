#!/usr/bin/env python3
"""
TRIA Toolbox Codec - Clean-Room 511-Tap WLS Pseudo-QMF Prototype Generator
License: Apache-2.0 (Copyright 2026 DAI0654-TRIA)

Generates the symmetric 511-tap Type-I FIR prototype half-window `WLS_PROTO_HALF`
(`h[1..=256]`, with `h[0] = 0` and `h[512 - n] = h[n]`) purely from:
  1. Public MPEG-1 Layer III structural geometry (M = 32 subbands, L = 511 taps, fc = pi/64).
  2. Public MDCT alias-reduction butterfly ratios c_1..c_7 (ISO/IEC 11172-3 Table B.9).
  3. Standard Weighted Least-Squares (WLS) linear system solved via NumPy.

No ISO Table B.3 window coefficients or third-party codec tables are read or referenced.

Usage:
  python3 tools/generate_wls_window.py                  # Print metrics & Rust array
  python3 tools/generate_wls_window.py --verify src/mp3/tables.rs
  python3 tools/generate_wls_window.py --update src/mp3/tables.rs
"""

import argparse
import re
import sys
import numpy as np

# Public MPEG-1 Layer III alias-reduction ratios c_0..c_7 (ISO/IEC 11172-3 Table B.9)
ALIAS_CI = np.array([-0.6, -0.535, -0.33, -0.185, -0.095, -0.041, -0.0142, -0.0037])


def design_wls_proto_half() -> np.ndarray:
    """
    Solve a deterministic Weighted Least-Squares (WLS) design for a 511-tap
    Type-I symmetric FIR low-pass prototype (256 free cosine weights a[0..=255],
    where h[256] = a[0] and h[256 - k] = h[256 + k] = 0.5 * a[k] for k = 1..255).

    Target response H(w) on w in [0, pi], with fc = pi / 64:
      - Passband [0, 0.25*fc]: H(w) = 1.0
      - Transition band around fc: derived from power-complementary pairing of
        the public MDCT butterfly ratios |c_1..c_7| at w = fc +/- (i + 0.5)*(fc/9)
        plus H(fc) = 1/sqrt(2)
      - Stopband [2.0*fc, pi]: H(w) = 0.0 (heavier weight for >= 2.2*fc)
    """
    fc = np.pi / 64.0
    ks = np.arange(256, dtype=np.float64)  # k = 0..255

    def cos_row(w: float) -> np.ndarray:
        return np.cos(w * ks)

    rows = []
    targets = []
    weights = []

    # 1. Exact DC = 1.0 constraint (high weight)
    rows.append(cos_row(0.0))
    targets.append(1.0)
    weights.append(500.0)

    # 2. Passband [0.02*fc .. 0.30*fc] -> 1.0
    for w in np.linspace(0.02 * fc, 0.30 * fc, 25):
        rows.append(cos_row(w))
        targets.append(1.0)
        weights.append(120.0)

    # 3. 3 dB point at w = fc -> 1 / sqrt(2)
    rows.append(cos_row(fc))
    targets.append(1.0 / np.sqrt(2.0))
    weights.append(200.0)

    # 4. Transition points paired to public MDCT alias-butterfly ratios c_1..c_7:
    #    If |H(fc + dw)| / |H(fc - dw)| = |c_i| and |H(fc - dw)|^2 + |H(fc + dw)|^2 = 1,
    #    then H(fc - dw) = 1 / sqrt(1 + c_i^2) and H(fc + dw) = |c_i| / sqrt(1 + c_i^2).
    for i in range(1, 8):
        dw = (i + 0.5) * (fc / 9.0)
        c = abs(ALIAS_CI[i])
        denom = np.sqrt(1.0 + c * c)
        h_lo = 1.0 / denom
        h_hi = c / denom
        rows.append(cos_row(fc - dw))
        targets.append(h_lo)
        weights.append(120.0)
        rows.append(cos_row(fc + dw))
        targets.append(h_hi)
        weights.append(120.0)

    # 5. Stopband [2.0*fc .. 2.2*fc] -> 0.0 (moderate weight for <= -81 dB)
    for w in np.linspace(2.0 * fc, 2.2 * fc, 60):
        rows.append(cos_row(w))
        targets.append(0.0)
        weights.append(500.0)

    # 6. Deep stopband [2.2*fc .. pi] -> 0.0 (high weight for <= -97 dB rejection)
    for w in np.linspace(2.2 * fc, np.pi, 2400):
        rows.append(cos_row(w))
        targets.append(0.0)
        weights.append(1800.0)

    A = np.vstack(rows)
    b = np.array(targets, dtype=np.float64)
    W = np.array(weights, dtype=np.float64)

    Aw = A * W[:, None]
    bw = b * W

    # Normal equations with tiny Tikhonov regularization for numerical determinism
    ata = Aw.T @ Aw + 1e-12 * np.eye(256)
    atb = Aw.T @ bw
    a = np.linalg.solve(ata, atb)

    # Reconstruct symmetric half-window h[1..=256] (index 0 -> h[1], index 255 -> h[256])
    half = np.zeros(256, dtype=np.float64)
    half[255] = a[0]
    for k in range(1, 256):
        half[255 - k] = 0.5 * a[k]

    # Exact DC normalization: h[256] + 2 * sum(h[1..255]) == 1.0
    dc = half[255] + 2.0 * np.sum(half[:255])
    half /= dc
    return half


def evaluate_window(half: np.ndarray) -> dict:
    h = np.zeros(512, dtype=np.float64)
    h[1:257] = half
    h[257:512] = half[254::-1]

    nfft = 65536
    H = np.abs(np.fft.rfft(h, nfft))
    freqs = np.linspace(0.0, 1.0, nfft // 2 + 1)
    fc = 1.0 / 64.0
    Hn = H / H[0]

    pb_ripple = float(np.max(np.abs(Hn[freqs <= 0.4 * fc] - 1.0)))
    k_fc = int(round(fc * (nfft // 2)))
    pc_err = float(max(abs(Hn[k] ** 2 + Hn[2 * k_fc - k] ** 2 - 1.0) for k in range(k_fc + 1)))
    sb20 = float(20.0 * np.log10(np.max(Hn[freqs >= 2.0 * fc]) + 1e-18))
    sb22 = float(20.0 * np.log10(np.max(Hn[freqs >= 2.2 * fc]) + 1e-18))

    ratios = []
    for i in range(8):
        dw = (i + 0.5) * (fc / 9.0)
        k_lo = int(round((fc - dw) * (nfft // 2)))
        k_hi = int(round((fc + dw) * (nfft // 2)))
        ratios.append(float(Hn[k_hi] / max(Hn[k_lo], 1e-12)))

    return {
        "dc": float(H[0]),
        "h256": float(h[256]),
        "pb_ripple": pb_ripple,
        "pc_err": pc_err,
        "sb20_db": sb20,
        "sb22_db": sb22,
        "ratios": ratios,
    }


def format_rust_array(half: np.ndarray) -> str:
    lines = ["const WLS_PROTO_HALF: [f64; 256] = ["]
    for i in range(0, 256, 4):
        chunk = ", ".join(f"{half[j]:.12e}" for j in range(i, i + 4))
        lines.append(f"    {chunk},")
    lines.append("];")
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description="Clean-room 511-tap WLS pseudo-QMF window generator")
    parser.add_argument("--verify", metavar="TABLES_RS", help="Verify WLS_PROTO_HALF in tables.rs matches this script")
    parser.add_argument("--update", metavar="TABLES_RS", help="Update WLS_PROTO_HALF in tables.rs with generated values")
    args = parser.parse_args()

    half = design_wls_proto_half()
    m = evaluate_window(half)
    print(f"H(0)                    : {m['dc']:.12f}")
    print(f"h[256]                  : {m['h256']:.12e}")
    print(f"Passband ripple <=0.4fc : {m['pb_ripple']:.3e}")
    print(f"Power-comp max error    : {m['pc_err']:.3e}")
    print(f"Stopband >= 2.0*fc      : {m['sb20_db']:.2f} dB")
    print(f"Stopband >= 2.2*fc      : {m['sb22_db']:.2f} dB")
    print("Butterfly ratios |H(fc+dw)/H(fc-dw)| vs |c_i|:")
    for i, r in enumerate(m["ratios"]):
        c = abs(ALIAS_CI[i])
        print(f"  i={i}: generated={r:.4f}  |c_i|={c:.4f}  diff={r - c:+.4f}")

    if args.verify:
        with open(args.verify, "r", encoding="utf-8") as f:
            txt = f.read()
        match = re.search(r"const WLS_PROTO_HALF: \[f64; 256\] = \[(.*?)\];", txt, re.S)
        if not match:
            print(f"[FAIL] WLS_PROTO_HALF not found in {args.verify}", file=sys.stderr)
            return 1
        existing = np.array([float(x) for x in re.findall(r"[-+]?\d+\.\d+e[-+]\d+", match.group(1))])
        if len(existing) != 256:
            print(f"[FAIL] expected 256 entries, got {len(existing)}", file=sys.stderr)
            return 1
        max_diff = float(np.max(np.abs(existing - half)))
        print(f"Verify against {args.verify}: max_abs_diff = {max_diff:.3e}")
        if max_diff > 1e-11:
            print("[FAIL] mismatch exceeds 1e-11", file=sys.stderr)
            return 1
        print("[PASS] exact reproducible match (<= 1e-11)")
        return 0

    if args.update:
        with open(args.update, "r", encoding="utf-8") as f:
            txt = f.read()
        new_block = format_rust_array(half)
        new_txt, n = re.subn(
            r"const WLS_PROTO_HALF: \[f64; 256\] = \[.*?\];",
            new_block,
            txt,
            count=1,
            flags=re.S,
        )
        if n != 1:
            print(f"[FAIL] could not replace WLS_PROTO_HALF in {args.update}", file=sys.stderr)
            return 1
        with open(args.update, "w", encoding="utf-8") as f:
            f.write(new_txt)
        print(f"[UPDATED] wrote deterministic WLS_PROTO_HALF to {args.update}")
        return 0

    print("\n" + format_rust_array(half))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
