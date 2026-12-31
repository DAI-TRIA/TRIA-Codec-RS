#!/usr/bin/env bash
# TRIA Toolbox Codec (`tria_codec`) Verification Script
# License: Apache-2.0 (Copyright 2026 DAI0654-TRIA)
#
# Verifies:
#   1. Zero-warning compilation via plain `rustc` (zero external crates, zero unsafe)
#   2. Built-in `self-test` (N6, CRC/MD5, Huffman Kraft, FLAC bit-exact, MP3 roundtrip, Short-block pre-echo)
#   3. Binary size and processing speed (`bench`)
#   4. Bidirectional `ffmpeg` interoperability (FLAC 16/24-bit mono/stereo + MP3 128/192/320k + Short-block pre-echo + Metadata/Cover Art)

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR"

BUILD_DIR="$(mktemp -d "${TMPDIR:-/tmp}/tria_codec_verify.XXXXXX")"
trap 'rm -rf "$BUILD_DIR"' EXIT

echo "=== 1. Compiling with plain rustc (-O -D warnings) ==="
rustc --version
rustc --edition 2021 -O -D warnings \
  --crate-type lib --crate-name tria_codec \
  src/lib.rs -o "$BUILD_DIR/libtria_codec.rlib"
rustc --edition 2021 -O -D warnings \
  --extern "tria_codec=$BUILD_DIR/libtria_codec.rlib" \
  src/main.rs -o "$BUILD_DIR/tria_codec"

BIN="$BUILD_DIR/tria_codec"
if command -v strip >/dev/null 2>&1; then
  cp "$BIN" "$BUILD_DIR/tria_codec_stripped"
  strip "$BUILD_DIR/tria_codec_stripped"
  SIZE_STRIPPED="$(wc -c < "$BUILD_DIR/tria_codec_stripped" | tr -d ' ')"
  echo "[PASS] rustc -O -D warnings succeeded (stripped binary: ${SIZE_STRIPPED} bytes)"
else
  SIZE_RAW="$(wc -c < "$BIN" | tr -d ' ')"
  echo "[PASS] rustc -O -D warnings succeeded (binary: ${SIZE_RAW} bytes)"
fi

echo ""
echo "=== 2. Running built-in self-test ==="
"$BIN" self-test

echo ""
echo "=== 3. Running speed benchmark ==="
"$BIN" bench

if command -v ffmpeg >/dev/null 2>&1 && command -v python3 >/dev/null 2>&1; then
  echo ""
  echo "=== 4. Running bidirectional ffmpeg interoperability tests ==="
  ffmpeg -version | head -n 1
  python3 - "$BIN" "$BUILD_DIR" << 'PYEOF'
import math, struct, subprocess, sys, wave
from pathlib import Path

bin_path = sys.argv[1]
tmp = Path(sys.argv[2])
sr = 44100

def write_wav(path, ch, bits, samples):
    with wave.open(str(path), "wb") as w:
        w.setnchannels(ch)
        w.setsampwidth(bits // 8)
        w.setframerate(sr)
        if bits == 16:
            w.writeframes(struct.pack(f"<{len(samples)}h", *samples))
        else:
            b = bytearray()
            for s in samples:
                v = s & 0xFFFFFF
                b.extend((v & 0xFF, (v >> 8) & 0xFF, (v >> 16) & 0xFF))
            w.writeframes(bytes(b))

def read_wav_ints(path):
    data = Path(path).read_bytes()
    assert data[:4] == b"RIFF" and data[8:12] == b"WAVE"
    pos = 12
    ch = bits = 0
    raw = b""
    while pos + 8 <= len(data):
        cid = data[pos:pos+4]
        csz = struct.unpack_from("<I", data, pos+4)[0]
        body = data[pos+8:pos+8+csz]
        if cid == b"fmt ":
            ch = struct.unpack_from("<H", body, 2)[0]
            bits = struct.unpack_from("<H", body, 14)[0]
        elif cid == b"data":
            raw = body
        pos += 8 + csz + (csz & 1)
    if bits == 16:
        vals = list(struct.unpack(f"<{len(raw)//2}h", raw))
    elif bits == 24:
        vals = []
        for i in range(0, len(raw), 3):
            v = raw[i] | (raw[i+1] << 8) | (raw[i+2] << 16)
            if v & 0x800000:
                v -= 0x1000000
            vals.append(v)
    else:
        raise RuntimeError(f"unexpected bit depth {bits}")
    return ch, bits, vals

def check_mp3(name, ref, dec, ch):
    scale = 1.0 / 32768.0
    best_lag, best_c = 0, -2.0
    for lag in range(0, 2600):
        sxy = sxx = syy = 0.0
        for i in range(4000, 12000):
            j = i + lag
            if j * ch >= len(dec):
                break
            x = ref[i * ch] * scale
            y = dec[j * ch] * scale
            sxy += x * y
            sxx += x * x
            syy += y * y
        c = sxy / math.sqrt(sxx * syy + 1e-18)
        if c > best_c:
            best_c = c
            best_lag = lag
    sp = ep = dp = 0.0
    for i in range(4000, 36000):
        j = i + best_lag
        if j * ch >= len(dec):
            break
        for ci in range(ch):
            x = ref[i * ch + ci] * scale
            y = dec[j * ch + ci] * scale
            sp += x * x
            dp += y * y
            ep += (x - y) ** 2
    snr = 10.0 * math.log10(sp / (ep + 1e-18))
    gain = math.sqrt(dp / (sp + 1e-18))
    assert best_c >= 0.95 and snr >= 18.0, f"{name} failed: corr={best_c:.4f}, SNR={snr:.2f} dB"
    print(f"  [PASS] {name:24s}: lag={best_lag:4d} corr={best_c:.6f} gain={gain:.4f} SNR={snr:5.2f} dB")

print("-- FLAC <-> ffmpeg (16/24-bit, mono/stereo) --")
for bits in (16, 24):
    for ch in (1, 2):
        max_a = (1 << (bits - 1)) - 1
        samps = []
        for n in range(sr):
            t = n / sr
            l = int(round((0.5 * math.sin(2 * math.pi * 440 * t) + 0.25 * math.sin(2 * math.pi * 1320 * t)) * max_a * 0.8))
            samps.append(l)
            if ch == 2:
                r = int(round((0.45 * math.sin(2 * math.pi * 440 * t + 0.2) + 0.2 * math.sin(2 * math.pi * 880 * t)) * max_a * 0.8))
                samps.append(r)
        wav_in = tmp / f"in_{bits}_{ch}.wav"
        write_wav(wav_in, ch, bits, samps)

        fl_ours = tmp / f"ours_{bits}_{ch}.flac"
        wav_ff = tmp / f"ffdec_{bits}_{ch}.wav"
        subprocess.run([bin_path, "encode-flac", str(wav_in), str(fl_ours)], check=True, stdout=subprocess.DEVNULL)
        pcm_fmt = "pcm_s16le" if bits == 16 else "pcm_s24le"
        subprocess.run(["ffmpeg", "-y", "-v", "error", "-i", str(fl_ours), "-c:a", pcm_fmt, str(wav_ff)], check=True)
        _, _, dec_ff = read_wav_ints(wav_ff)
        assert dec_ff == samps, f"FLAC ours->ffmpeg mismatch {bits}b {ch}ch"

        fl_ff = tmp / f"ff_{bits}_{ch}.flac"
        wav_ours = tmp / f"ourdec_{bits}_{ch}.wav"
        subprocess.run(["ffmpeg", "-y", "-v", "error", "-i", str(wav_in), "-c:a", "flac", str(fl_ff)], check=True)
        subprocess.run([bin_path, "decode-flac", str(fl_ff), str(wav_ours)], check=True, stdout=subprocess.DEVNULL)
        _, _, dec_ours = read_wav_ints(wav_ours)
        assert dec_ours == samps, f"FLAC ffmpeg->ours mismatch {bits}b {ch}ch"
        print(f"  [PASS] FLAC {bits}-bit {ch}ch: Ours->ffmpeg BIT-EXACT & ffmpeg->Ours BIT-EXACT")

print("-- MP3 <-> ffmpeg (44.1 kHz, 128/192/320 kbps, mono/stereo) --")
for ch in (1, 2):
    samps = []
    for n in range(sr):
        t = n / sr
        l = int(round((0.45 * math.sin(2 * math.pi * 440 * t) + 0.25 * math.sin(2 * math.pi * 1108.73 * t) + 0.12 * math.sin(2 * math.pi * 2793.83 * t)) * 28000))
        samps.append(l)
        if ch == 2:
            r = int(round((0.42 * math.sin(2 * math.pi * 440 * t + 0.15) + 0.22 * math.sin(2 * math.pi * 880 * t) + 0.15 * math.sin(2 * math.pi * 3520 * t)) * 28000))
            samps.append(r)
    wav_in = tmp / f"mp3in_{ch}.wav"
    write_wav(wav_in, ch, 16, samps)
    for br in (128, 192, 320):
        mp3_ours = tmp / f"ours_{br}_{ch}.mp3"
        wav_ff = tmp / f"ours_ff_{br}_{ch}.wav"
        subprocess.run([bin_path, "encode-mp3", str(wav_in), str(mp3_ours), str(br)], check=True, stdout=subprocess.DEVNULL)
        subprocess.run(["ffmpeg", "-y", "-v", "error", "-i", str(mp3_ours), str(wav_ff)], check=True)
        _, _, dec_ff = read_wav_ints(wav_ff)
        check_mp3(f"Our->{br}k {ch}ch->ffmpeg", samps, dec_ff, ch)

        mp3_lame = tmp / f"lame_{br}_{ch}.mp3"
        wav_ours = tmp / f"lame_our_{br}_{ch}.wav"
        subprocess.run(["ffmpeg", "-y", "-v", "error", "-i", str(wav_in), "-c:a", "libmp3lame", "-b:a", f"{br}k", str(mp3_lame)], check=True)
        subprocess.run([bin_path, "decode-mp3", str(mp3_lame), str(wav_ours)], check=True, stdout=subprocess.DEVNULL)
        _, _, dec_ours = read_wav_ints(wav_ours)
        check_mp3(f"LAME->{br}k {ch}ch->Ours", samps, dec_ours, ch)

print("-- MP3 Short-Block Pre-Echo A/B -> ffmpeg (128/192 kbps Stereo) --")
onset = 22050
tr_samps = [0] * (sr * 2)
rng = 0x9E3779B97F4A7C15
for n in range(onset, min(sr, onset + int(0.08 * sr))):
    dt = (n - onset) / sr
    rng ^= (rng >> 12) & 0xFFFFFFFFFFFFFFFF
    rng ^= (rng << 25) & 0xFFFFFFFFFFFFFFFF
    rng ^= (rng >> 27) & 0xFFFFFFFFFFFFFFFF
    u = (((rng * 0x2545F4914F6CDD1D) & 0xFFFFFFFFFFFFFFFF) >> 11) / (1 << 53) * 2.0 - 1.0
    sig = 0.55 * math.exp(-dt * 180.0) * u + 0.25 * math.exp(-dt * 55.0) * math.sin(2 * math.pi * 3800 * dt) + 0.18 * math.exp(-dt * 55.0) * math.sin(2 * math.pi * 7400 * dt)
    v = max(-32767, min(32767, int(round(sig * 29000))))
    tr_samps[n * 2] = v
    tr_samps[n * 2 + 1] = v
wav_tr = tmp / "transient.wav"
write_wav(wav_tr, 2, 16, tr_samps)
for br in (128, 192):
    mp3_s = tmp / f"tr_short_{br}.mp3"
    mp3_l = tmp / f"tr_long_{br}.mp3"
    wav_s = tmp / f"tr_short_{br}_ff.wav"
    wav_l = tmp / f"tr_long_{br}_ff.wav"
    out_s = subprocess.check_output([bin_path, "encode-mp3", str(wav_tr), str(mp3_s), str(br)], text=True)
    assert "short_gr=0" not in out_s, f"Short block did not trigger at {br}k: {out_s}"
    subprocess.run([bin_path, "encode-mp3", str(wav_tr), str(mp3_l), str(br), "--no-short-blocks"], check=True, stdout=subprocess.DEVNULL)
    subprocess.run(["ffmpeg", "-y", "-v", "error", "-i", str(mp3_s), str(wav_s)], check=True)
    subprocess.run(["ffmpeg", "-y", "-v", "error", "-i", str(mp3_l), str(wav_l)], check=True)
    _, _, dec_s = read_wav_ints(wav_s)
    _, _, dec_l = read_wav_ints(wav_l)
    def pre_db(dec):
        sq = sum((dec[(i + 1057) * 2] / 32768.0) ** 2 for i in range(onset - 529, onset - 88))
        return 20.0 * math.log10(math.sqrt(sq / 441.0) + 1e-9)
    db_s = pre_db(dec_s)
    db_l = pre_db(dec_l)
    assert db_s < db_l - 3.0, f"Short block did not suppress pre-echo at {br}k: {db_s:.2f} vs {db_l:.2f}"
    print(f"  [PASS] MP3 {br}k Short->ffmpeg: pre-echo RMS {db_s:6.2f} dB vs {db_l:6.2f} dB Long-only ({db_l - db_s:+.1f} dB improvement)")

print("-- Metadata <-> ffprobe (ID3v2.4 UTF-8 on MP3 & Vorbis Comment on FLAC) --")
wav_tag = tmp / "mp3in_2.wav"
mp3_tag = tmp / "tagged.mp3"
flac_tag = tmp / "tagged.flac"
cover_png = tmp / "cover.png"
cover_bytes = bytes([
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A,
    0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
    0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xDE,
    0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54,
    0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00, 0x00,
    0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0,
    0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44,
    0xAE, 0x42, 0x60, 0x82,
])
cover_png.write_bytes(cover_bytes)
tag_args = [
    "--title", "TRIA テスト曲",
    "--artist", "DAI0654-TRIA",
    "--album", "TRIA Toolbox",
    "--track", "1",
    "--year", "2026",
    "--genre", "Electronic",
    "--comment", "Pure-Rust ID3v2.4",
    "--cover", str(cover_png),
]
subprocess.run([bin_path, "encode-mp3", str(wav_tag), str(mp3_tag), "192"] + tag_args, check=True, stdout=subprocess.DEVNULL)
subprocess.run([bin_path, "encode-flac", str(wav_tag), str(flac_tag)] + tag_args, check=True, stdout=subprocess.DEVNULL)
for label, fpath, ext_name in [("MP3 ID3v2.4+APIC", mp3_tag, "ext_mp3.png"), ("FLAC Vorbis+PICTURE", flac_tag, "ext_flac.png")]:
    out = subprocess.check_output(
        ["ffprobe", "-v", "error", "-show_entries", "format_tags:stream=codec_name:stream_disposition=attached_pic", "-of", "default=noprint_wrappers=1", str(fpath)],
        text=True,
    )
    assert "TRIA テスト曲" in out and "DAI0654-TRIA" in out and "codec_name=png" in out and "DISPOSITION:attached_pic=1" in out, f"{label} ffprobe mismatch:\n{out}"
    ext_path = tmp / ext_name
    our_out = subprocess.check_output([bin_path, "read-tags", str(fpath), "--extract-cover", str(ext_path)], text=True)
    assert "title=TRIA テスト曲" in our_out and "cover=image/png" in our_out, f"{label} read-tags mismatch:\n{our_out}"
    assert ext_path.read_bytes() == cover_bytes, f"{label} extracted cover bytes mismatch"
    print(f"  [PASS] {label}: ffprobe attached_pic=png + exact cover extraction verified")

PYEOF
else
  echo ""
  echo "[SKIP] ffmpeg or python3 not found; skipped external interoperability test."
fi

echo ""
echo "=== VERIFICATION COMPLETE ==="
