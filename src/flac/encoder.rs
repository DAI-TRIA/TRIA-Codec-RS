// TRIA Toolbox Codec - Pure-Rust Standard FLAC Encoder with N6 Ternary Selection
// License: Apache-2.0 (Copyright 2026 DAI0654-TRIA)

use std::f64::consts::PI;

use crate::bitstream::{crc16_flac, crc8_flac, flac_pcm_md5, BitWriter};
use crate::flac::{FlacEncodeConfig, FlacEncodeStats};
use crate::metadata::{encode_flac_picture, encode_vorbis_comment};
use crate::n6::{compare_cost_trit, n6_consensus, n6_vote3, quantize_trit_f64, Trit};
use crate::pcm::PcmBuffer;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StereoMode {
    Independent = 1,
    LeftSide = 8,
    RightSide = 9,
    MidSide = 10,
}

pub fn encode(pcm: &PcmBuffer, cfg: &FlacEncodeConfig) -> Result<(Vec<u8>, FlacEncodeStats), String> {
    if pcm.channels == 0 || pcm.channels > 2 {
        return Err(format!("FLAC encoder supports 1 or 2 channels, got {}", pcm.channels));
    }
    if pcm.bits_per_sample != 16 && pcm.bits_per_sample != 24 {
        return Err(format!("FLAC encoder supports 16 or 24 bit PCM, got {}", pcm.bits_per_sample));
    }
    let block_size = cfg.block_size.clamp(64, 65535);
    let total_frames = pcm.num_frames();
    let chs = pcm.channels as usize;
    let bps = pcm.bits_per_sample as u32;

    let md5 = flac_pcm_md5(&pcm.samples, pcm.bits_per_sample);

    let vc_payload = cfg
        .metadata
        .as_ref()
        .filter(|m| !m.has_no_text_tags())
        .map(|m| encode_vorbis_comment(m, "TRIA-Codec-RS 0.2.6"));
    let pic_payload = cfg
        .metadata
        .as_ref()
        .and_then(|m| m.cover_art.as_ref())
        .filter(|a| !a.data.is_empty())
        .map(encode_flac_picture);
    let has_extra_meta = vc_payload.is_some() || pic_payload.is_some();

    // Reserve space for "fLaC" + 4-byte metadata header + 34-byte STREAMINFO = 42 bytes
    let mut out = Vec::with_capacity(42 + pcm.samples.len() * (bps as usize / 8));
    out.extend_from_slice(b"fLaC");
    out.resize(42, 0);

    // Emit optional VORBIS_COMMENT (type 4) and PICTURE (type 6) metadata blocks
    if let Some(ref vc) = vc_payload {
        let len = vc.len();
        if len > 0x00FF_FFFF {
            return Err("FLAC VORBIS_COMMENT metadata block exceeds 16 MiB limit".to_string());
        }
        let is_last_flag = if pic_payload.is_some() { 0x00u8 } else { 0x80u8 };
        out.push(is_last_flag | 4);
        out.push(((len >> 16) & 0xFF) as u8);
        out.push(((len >> 8) & 0xFF) as u8);
        out.push((len & 0xFF) as u8);
        out.extend_from_slice(vc);
    }
    if let Some(ref pic) = pic_payload {
        let len = pic.len();
        if len > 0x00FF_FFFF {
            return Err("FLAC PICTURE metadata block exceeds 16 MiB limit".to_string());
        }
        out.push(0x80 | 6); // is_last = 1, block_type = PICTURE (6)
        out.push(((len >> 16) & 0xFF) as u8);
        out.push(((len >> 8) & 0xFF) as u8);
        out.push((len & 0xFF) as u8);
        out.extend_from_slice(pic);
    }

    let mut stats = FlacEncodeStats::default();
    let mut min_frame_size = u32::MAX;
    let mut max_frame_size = 0u32;
    let mut min_block_size = u16::MAX;
    let mut max_block_size = 0u16;

    let mut frame_idx = 0u64;
    let mut offset = 0usize;

    let mut ch0_buf = Vec::with_capacity(block_size);
    let mut ch1_buf = Vec::with_capacity(block_size);

    while offset < total_frames {
        let n = (total_frames - offset).min(block_size);
        min_block_size = min_block_size.min(n as u16);
        max_block_size = max_block_size.max(n as u16);

        ch0_buf.clear();
        ch1_buf.clear();
        if chs == 1 {
            for i in 0..n {
                ch0_buf.push(pcm.samples[offset + i] as i64);
            }
        } else {
            for i in 0..n {
                let idx = (offset + i) * 2;
                ch0_buf.push(pcm.samples[idx] as i64);
                ch1_buf.push(pcm.samples[idx + 1] as i64);
            }
        }

        let frame_bytes = encode_frame(
            frame_idx,
            pcm.sample_rate,
            chs,
            bps,
            &ch0_buf,
            &ch1_buf,
            cfg,
            &mut stats,
        );

        let fsz = frame_bytes.len() as u32;
        min_frame_size = min_frame_size.min(fsz);
        max_frame_size = max_frame_size.max(fsz);
        out.extend_from_slice(&frame_bytes);

        offset += n;
        frame_idx += 1;
        stats.frames += 1;
    }

    if total_frames == 0 {
        min_block_size = block_size as u16;
        max_block_size = block_size as u16;
        min_frame_size = 0;
        max_frame_size = 0;
    }

    // Write STREAMINFO metadata block at bytes 4..42
    let mut si = BitWriter::with_capacity(38);
    si.write_bits(if has_extra_meta { 0 } else { 1 }, 1); // is_last
    si.write_bits(0, 7); // block_type = STREAMINFO (0)
    si.write_bits(34, 24); // length = 34 bytes
    si.write_bits(min_block_size as u64, 16);
    si.write_bits(max_block_size as u64, 16);
    si.write_bits((min_frame_size & 0x00FF_FFFF) as u64, 24);
    si.write_bits((max_frame_size & 0x00FF_FFFF) as u64, 24);
    si.write_bits(pcm.sample_rate as u64, 20);
    si.write_bits((pcm.channels - 1) as u64, 3);
    si.write_bits((bps - 1) as u64, 5);
    si.write_bits(total_frames as u64, 36);
    si.write_bytes(&md5);
    let si_bytes = si.into_bytes();
    out[4..42].copy_from_slice(&si_bytes[..38]);

    stats.total_bytes = out.len();
    Ok((out, stats))
}

fn block_size_code(n: usize) -> (u64, Option<(u64, u32)>) {
    match n {
        192 => (1, None),
        576 => (2, None),
        1152 => (3, None),
        2304 => (4, None),
        4608 => (5, None),
        256 => (8, None),
        512 => (9, None),
        1024 => (10, None),
        2048 => (11, None),
        4096 => (12, None),
        8192 => (13, None),
        16384 => (14, None),
        32768 => (15, None),
        1..=256 => (6, Some(((n - 1) as u64, 8))),
        _ => (7, Some(((n - 1) as u64, 16))),
    }
}

fn sample_rate_code(sr: u32) -> u64 {
    match sr {
        88200 => 1,
        176400 => 2,
        192000 => 3,
        8000 => 4,
        16000 => 5,
        22050 => 6,
        24000 => 7,
        32000 => 8,
        44100 => 9,
        48000 => 10,
        96000 => 11,
        _ => 0, // get from STREAMINFO
    }
}

fn bps_code(bps: u32) -> u64 {
    match bps {
        8 => 1,
        12 => 2,
        16 => 4,
        20 => 5,
        24 => 6,
        _ => 0,
    }
}

fn write_utf8_u64(bw: &mut BitWriter, v: u64) {
    if v <= 0x7F {
        bw.write_bits(v, 8);
    } else if v <= 0x7FF {
        bw.write_bits(0xC0 | (v >> 6), 8);
        bw.write_bits(0x80 | (v & 0x3F), 8);
    } else if v <= 0xFFFF {
        bw.write_bits(0xE0 | (v >> 12), 8);
        bw.write_bits(0x80 | ((v >> 6) & 0x3F), 8);
        bw.write_bits(0x80 | (v & 0x3F), 8);
    } else if v <= 0x1F_FFFF {
        bw.write_bits(0xF0 | (v >> 18), 8);
        bw.write_bits(0x80 | ((v >> 12) & 0x3F), 8);
        bw.write_bits(0x80 | ((v >> 6) & 0x3F), 8);
        bw.write_bits(0x80 | (v & 0x3F), 8);
    } else if v <= 0x3FF_FFFF {
        bw.write_bits(0xF8 | (v >> 24), 8);
        bw.write_bits(0x80 | ((v >> 18) & 0x3F), 8);
        bw.write_bits(0x80 | ((v >> 12) & 0x3F), 8);
        bw.write_bits(0x80 | ((v >> 6) & 0x3F), 8);
        bw.write_bits(0x80 | (v & 0x3F), 8);
    } else {
        bw.write_bits(0xFC | (v >> 30), 8);
        bw.write_bits(0x80 | ((v >> 24) & 0x3F), 8);
        bw.write_bits(0x80 | ((v >> 18) & 0x3F), 8);
        bw.write_bits(0x80 | ((v >> 12) & 0x3F), 8);
        bw.write_bits(0x80 | ((v >> 6) & 0x3F), 8);
        bw.write_bits(0x80 | (v & 0x3F), 8);
    }
}

/// Select stereo channel decorrelation using N6 ternary voting with safe-hold fallback.
fn select_stereo_mode_n6(
    left: &[i64],
    right: &[i64],
    stats: &mut FlacEncodeStats,
) -> (StereoMode, Vec<i64>, Vec<i64>) {
    let n = left.len();
    let mut mid = Vec::with_capacity(n);
    let mut side = Vec::with_capacity(n);

    let mut cost_l: i64 = 0;
    let mut cost_r: i64 = 0;
    let mut cost_m: i64 = 0;
    let mut cost_s: i64 = 0;

    // First-order difference energy (correlates closely with Rice residual bit cost)
    let mut prev_l = 0i64;
    let mut prev_r = 0i64;
    let mut prev_m = 0i64;
    let mut prev_s = 0i64;

    for i in 0..n {
        let l = left[i];
        let r = right[i];
        let m = (l + r) >> 1;
        let s = l - r;
        mid.push(m);
        side.push(s);

        if i > 0 {
            cost_l += (l - prev_l).abs();
            cost_r += (r - prev_r).abs();
            cost_m += (m - prev_m).abs();
            cost_s += (s - prev_s).abs();
        }
        prev_l = l;
        prev_r = r;
        prev_m = m;
        prev_s = s;
    }

    let ind_cost = cost_l + cost_r;
    let ms_cost = cost_m + cost_s;
    let ls_cost = cost_l + cost_s;
    let rs_cost = cost_s + cost_r;

    // Margin of 3% of independent cost defines the uncertain Hold zone
    let margin = (ind_cost / 33).max(16);

    let vote_ms = compare_cost_trit(ms_cost, ind_cost, margin);
    let vote_ls = compare_cost_trit(ls_cost, ind_cost, margin);
    let vote_rs = compare_cost_trit(rs_cost, ind_cost, margin);

    // Combine decorrelation votes via N6 3-input voting cell
    let decorr_decision = n6_vote3(vote_ms, vote_ls, vote_rs);
    stats.n6_stereo.record(decorr_decision);

    if decorr_decision != Trit::Pos {
        // Hold (0) or Neg (-1): safe standard independent stereo
        return (StereoMode::Independent, left.to_vec(), right.to_vec());
    }

    // Decorrelation clearly wins: pick lowest-cost decorrelated mode via N6 comparisons
    let ms_vs_ls = compare_cost_trit(ms_cost, ls_cost, margin / 4);
    let ms_vs_rs = compare_cost_trit(ms_cost, rs_cost, margin / 4);
    let ms_win = n6_consensus(ms_vs_ls, ms_vs_rs);

    if ms_win == Trit::Pos || (ms_cost <= ls_cost && ms_cost <= rs_cost) {
        (StereoMode::MidSide, mid, side)
    } else if ls_cost <= rs_cost {
        (StereoMode::LeftSide, left.to_vec(), side)
    } else {
        (StereoMode::RightSide, side, right.to_vec())
    }
}

#[allow(clippy::too_many_arguments)]
fn encode_frame(
    frame_idx: u64,
    sample_rate: u32,
    channels: usize,
    bps: u32,
    ch0: &[i64],
    ch1: &[i64],
    cfg: &FlacEncodeConfig,
    stats: &mut FlacEncodeStats,
) -> Vec<u8> {
    let n = ch0.len();
    let (bs_code, bs_extra) = block_size_code(n);
    let sr_code = sample_rate_code(sample_rate);
    let ss_code = bps_code(bps);

    let (ch_assign, sf0_data, sf1_data, bps0, bps1) = if channels == 1 {
        (0u64, ch0.to_vec(), Vec::new(), bps, bps)
    } else {
        let (mode, a, b) = select_stereo_mode_n6(ch0, ch1, stats);
        match mode {
            StereoMode::Independent => (1u64, a, b, bps, bps),
            StereoMode::LeftSide => (8u64, a, b, bps, bps + 1),
            StereoMode::RightSide => (9u64, a, b, bps + 1, bps),
            StereoMode::MidSide => (10u64, a, b, bps, bps + 1),
        }
    };

    let mut bw = BitWriter::with_capacity(n * channels * (bps as usize / 8) + 64);

    // Frame header
    bw.write_bits(0x3FFE, 14); // sync
    bw.write_bits(0, 1); // reserved
    bw.write_bits(0, 1); // fixed blocksize strategy
    bw.write_bits(bs_code, 4);
    bw.write_bits(sr_code, 4);
    bw.write_bits(ch_assign, 4);
    bw.write_bits(ss_code, 3);
    bw.write_bits(0, 1); // reserved
    write_utf8_u64(&mut bw, frame_idx);
    if let Some((val, bits)) = bs_extra {
        bw.write_bits(val, bits);
    }
    bw.align_to_byte();
    let hdr_crc = crc8_flac(bw.as_bytes());
    bw.write_bits(hdr_crc as u64, 8);

    // Subframes
    encode_subframe(&mut bw, &sf0_data, bps0, cfg, stats);
    if channels == 2 {
        encode_subframe(&mut bw, &sf1_data, bps1, cfg, stats);
    }

    // Frame footer
    bw.align_to_byte();
    let frame_crc = crc16_flac(bw.as_bytes());
    bw.write_bits(frame_crc as u64, 16);
    bw.into_bytes()
}

fn encode_subframe(
    bw: &mut BitWriter,
    samples: &[i64],
    bps: u32,
    cfg: &FlacEncodeConfig,
    stats: &mut FlacEncodeStats,
) {
    let n = samples.len();

    // 1. Check CONSTANT
    let first = samples[0];
    if samples.iter().all(|&s| s == first) {
        bw.write_bits(0, 1); // zero pad
        bw.write_bits(0, 6); // CONSTANT
        bw.write_bits(0, 1); // no wasted bits
        bw.write_signed(first, bps);
        return;
    }

    // 2. Try FIXED orders 0..=4 and pick best
    let mut best_fixed_order = 0usize;
    let mut best_fixed_bits = usize::MAX;
    let mut best_fixed_res = Vec::new();
    let mut best_fixed_porder = 0u32;

    let max_fixed = 4.min(n.saturating_sub(1));
    for order in 0..=max_fixed {
        let res = compute_fixed_residuals(samples, order);
        let (porder, est_bits) = select_partition_and_cost(&res, n, order, cfg.max_partition_order, stats);
        let total = order * (bps as usize) + est_bits;
        if total < best_fixed_bits {
            best_fixed_bits = total;
            best_fixed_order = order;
            best_fixed_res = res;
            best_fixed_porder = porder;
        }
    }

    // 3. Optionally evaluate LPC candidate using N6 ternary gate
    let mut use_lpc = false;
    let mut lpc_coeffs = Vec::new();
    let mut lpc_shift = 0i32;
    let mut lpc_res = Vec::new();
    let mut lpc_porder = 0u32;
    let mut lpc_bits = usize::MAX;

    let lpc_order = cfg.lpc_order.clamp(1, 12);
    if cfg.enable_lpc && n > lpc_order + 8 {
        if let Some((coeffs, shift, res)) = compute_lpc_candidate(samples, lpc_order) {
            let (porder, est_bits) = select_partition_and_cost(&res, n, lpc_order, cfg.max_partition_order, stats);
            let overhead = lpc_order * (bps as usize) + 4 + 5 + lpc_order * 12;
            lpc_bits = overhead + est_bits;
            lpc_coeffs = coeffs;
            lpc_shift = shift;
            lpc_res = res;
            lpc_porder = porder;
        }
    }

    let verbatim_bits = n * (bps as usize);

    // N6 predictor decision: compare LPC vs FIXED and best-predicted vs VERBATIM
    let lpc_margin = (best_fixed_bits as i64 / 50).max(24);
    let vote_lpc_vs_fixed = if lpc_bits < usize::MAX {
        compare_cost_trit(lpc_bits as i64, best_fixed_bits as i64, lpc_margin)
    } else {
        Trit::Neg
    };
    let vote_lpc_vs_verb = if lpc_bits < usize::MAX {
        compare_cost_trit(lpc_bits as i64, verbatim_bits as i64, 16)
    } else {
        Trit::Neg
    };
    let lpc_decision = n6_consensus(vote_lpc_vs_fixed, vote_lpc_vs_verb);
    stats.n6_predictor.record(lpc_decision);

    if lpc_decision == Trit::Pos && lpc_bits < best_fixed_bits && lpc_bits < verbatim_bits {
        use_lpc = true;
    }

    // 4. Emit chosen subframe (safe fallback to VERBATIM if prediction doesn't save bits)
    if use_lpc {
        let mut trial = BitWriter::with_capacity(lpc_bits / 8 + 16);
        trial.write_bits(0, 1);
        trial.write_bits((32 + lpc_coeffs.len() - 1) as u64, 6); // LPC subframe type
        trial.write_bits(0, 1); // no wasted bits
        for &s in &samples[..lpc_coeffs.len()] {
            trial.write_signed(s, bps);
        }
        trial.write_bits(11, 4); // qlp_precision - 1 = 11 => 12-bit coeffs
        trial.write_signed(lpc_shift as i64, 5);
        for &c in &lpc_coeffs {
            trial.write_signed(c as i64, 12);
        }
        if encode_residuals(&mut trial, &lpc_res, n, lpc_coeffs.len(), lpc_porder)
            && trial.total_bits() < verbatim_bits + 8
        {
            append_bitwriter(bw, &trial);
            return;
        }
    }

    if best_fixed_bits < verbatim_bits {
        let mut trial = BitWriter::with_capacity(best_fixed_bits / 8 + 16);
        trial.write_bits(0, 1);
        trial.write_bits((8 + best_fixed_order) as u64, 6); // FIXED subframe type
        trial.write_bits(0, 1); // no wasted bits
        for &s in &samples[..best_fixed_order] {
            trial.write_signed(s, bps);
        }
        if encode_residuals(&mut trial, &best_fixed_res, n, best_fixed_order, best_fixed_porder)
            && trial.total_bits() < verbatim_bits + 8
        {
            append_bitwriter(bw, &trial);
            return;
        }
    }

    // Safe VERBATIM fallback
    bw.write_bits(0, 1);
    bw.write_bits(1, 6); // VERBATIM
    bw.write_bits(0, 1); // no wasted bits
    for &s in samples {
        bw.write_signed(s, bps);
    }
}

fn append_bitwriter(dst: &mut BitWriter, src: &BitWriter) {
    let total = src.total_bits();
    let full_bytes = total / 8;
    let rem_bits = total % 8;
    let raw = src.as_bytes();
    for &b in &raw[..full_bytes] {
        dst.write_bits(b as u64, 8);
    }
    if rem_bits > 0 {
        let copy = src.clone();
        let all = copy.into_bytes();
        let last = all[full_bytes];
        dst.write_bits((last >> (8 - rem_bits)) as u64, rem_bits as u32);
    }
}

fn compute_fixed_residuals(samples: &[i64], order: usize) -> Vec<i64> {
    let n = samples.len();
    let mut res = Vec::with_capacity(n.saturating_sub(order));
    for i in order..n {
        let pred = match order {
            0 => 0,
            1 => samples[i - 1],
            2 => 2 * samples[i - 1] - samples[i - 2],
            3 => 3 * samples[i - 1] - 3 * samples[i - 2] + samples[i - 3],
            4 => 4 * samples[i - 1] - 6 * samples[i - 2] + 4 * samples[i - 3] - samples[i - 4],
            _ => 0,
        };
        res.push(samples[i] - pred);
    }
    res
}

fn compute_lpc_candidate(samples: &[i64], order: usize) -> Option<(Vec<i32>, i32, Vec<i64>)> {
    let n = samples.len();
    if n <= order + 4 {
        return None;
    }

    // Apply Hann window for autocorrelation
    let mut windowed = Vec::with_capacity(n);
    let denom = (n - 1).max(1) as f64;
    for (i, &s) in samples.iter().enumerate() {
        let w = 0.5 - 0.5 * (2.0 * PI * (i as f64) / denom).cos();
        windowed.push((s as f64) * w);
    }

    let mut r = vec![0.0f64; order + 1];
    for lag in 0..=order {
        let mut sum = 0.0f64;
        for i in lag..n {
            sum += windowed[i] * windowed[i - lag];
        }
        r[lag] = sum;
    }
    if r[0] <= 1e-6 {
        return None;
    }

    // Levinson-Durbin recursion
    let mut a = vec![0.0f64; order];
    let mut prev_a = vec![0.0f64; order];
    let mut err = r[0];
    for i in 0..order {
        let mut acc = r[i + 1];
        for j in 0..i {
            acc -= a[j] * r[i - j];
        }
        let k = acc / err;
        if !k.is_finite() || k.abs() >= 0.9999 {
            return None;
        }
        prev_a[..=i].copy_from_slice(&a[..=i]);
        a[i] = k;
        for j in 0..i {
            a[j] = prev_a[j] - k * prev_a[i - 1 - j];
        }
        err *= 1.0 - k * k;
        if err <= 1e-12 {
            break;
        }
    }

    // Quantize coefficients to 12-bit signed integers (-2048..=2047)
    let max_abs = a.iter().fold(0.0f64, |m, &x| m.max(x.abs()));
    if max_abs <= 1e-9 || !max_abs.is_finite() {
        return None;
    }
    let qbits = 12i32;
    let raw_shift = (qbits - 1) - (max_abs.log2().floor() as i32) - 1;
    let shift = raw_shift.clamp(0, 15);
    let scale = (1u64 << shift) as f64;

    let mut qcoeffs = Vec::with_capacity(order);
    for &c in &a {
        let q = (c * scale).round() as i32;
        qcoeffs.push(q.clamp(-2048, 2047));
    }

    // Compute exact integer LPC residuals
    let mut res = Vec::with_capacity(n - order);
    for i in order..n {
        let mut sum = 0i64;
        for j in 0..order {
            sum += (qcoeffs[j] as i64) * samples[i - 1 - j];
        }
        let pred = sum >> shift;
        let diff = samples[i] - pred;
        if diff.abs() > (1i64 << 30) {
            return None;
        }
        res.push(diff);
    }

    Some((qcoeffs, shift, res))
}

#[inline]
fn zigzag_u64(v: i64) -> u64 {
    if v >= 0 {
        (v as u64) << 1
    } else {
        (((-v - 1) as u64) << 1) | 1
    }
}

fn select_partition_and_cost(
    residuals: &[i64],
    block_size: usize,
    pred_order: usize,
    max_porder: u32,
    stats: &mut FlacEncodeStats,
) -> (u32, usize) {
    // N6 partition dispersion gate: check if first half vs second half residual energy differs
    let max_allowed = if residuals.len() >= 16 {
        let mid = residuals.len() / 2;
        let e1: f64 = residuals[..mid].iter().map(|&r| (r.abs() as f64)).sum::<f64>() / (mid as f64);
        let e2: f64 = residuals[mid..].iter().map(|&r| (r.abs() as f64)).sum::<f64>()
            / ((residuals.len() - mid) as f64);
        let ratio = if e1.min(e2) > 1.0 {
            (e1.max(e2) / e1.min(e2)) - 1.0
        } else {
            0.0
        };
        let t_disp = quantize_trit_f64(ratio - 0.35, 0.15);
        let t_len = quantize_trit_f64((block_size as f64) - 512.0, 128.0);
        let decision = n6_consensus(t_disp, t_len);
        stats.n6_partition.record(decision);
        match decision {
            Trit::Pos => max_porder.min(6),
            Trit::Hold => max_porder.min(2),
            Trit::Neg => max_porder.min(1),
        }
    } else {
        0
    };

    let mut best_p = 0u32;
    let mut best_bits = usize::MAX;

    for p in 0..=max_allowed {
        let parts = 1usize << p;
        if block_size % parts != 0 {
            continue;
        }
        let part_len = block_size / parts;
        if part_len <= pred_order {
            break;
        }
        let bits = estimate_rice_bits(residuals, block_size, pred_order, p);
        if bits < best_bits {
            best_bits = bits;
            best_p = p;
        }
    }
    (best_p, best_bits)
}

fn best_rice_param(part: &[i64], max_k: u32) -> (u32, usize) {
    if part.is_empty() {
        return (0, 0);
    }
    let sum_u: u64 = part.iter().map(|&r| zigzag_u64(r)).sum();
    let mean = (sum_u as f64) / (part.len() as f64);
    let est_k = if mean <= 1.0 {
        0u32
    } else {
        (mean.log2().floor() as u32).min(max_k)
    };

    let mut best_k = est_k;
    let mut best_bits = usize::MAX;
    let lo = est_k.saturating_sub(1);
    let hi = (est_k + 2).min(max_k);
    for k in lo..=hi {
        let mut bits = 0usize;
        let mut runaway = false;
        for &r in part {
            let u = zigzag_u64(r);
            let q = u >> k;
            if q > 128 {
                runaway = true;
                break;
            }
            bits += (q as usize) + 1 + (k as usize);
        }
        if !runaway && bits < best_bits {
            best_bits = bits;
            best_k = k;
        }
    }
    (best_k, best_bits)
}

fn estimate_rice_bits(residuals: &[i64], block_size: usize, pred_order: usize, porder: u32) -> usize {
    let parts = 1usize << porder;
    let part_len = block_size / parts;
    let mut total = 2 + 4; // coding method + partition order
    let mut idx = 0usize;
    for p in 0..parts {
        let count = if p == 0 { part_len - pred_order } else { part_len };
        let slice = &residuals[idx..idx + count];
        idx += count;
        let (_, bits) = best_rice_param(slice, 30);
        if bits == usize::MAX {
            // Raw escape fallback estimate
            total += 5 + 5 + count * 24;
        } else {
            total += 5 + bits;
        }
    }
    total
}

fn encode_residuals(
    bw: &mut BitWriter,
    residuals: &[i64],
    block_size: usize,
    pred_order: usize,
    porder: u32,
) -> bool {
    let parts = 1usize << porder;
    let part_len = block_size / parts;

    // Decide RICE (4-bit param, max 14) vs RICE2 (5-bit param, max 30)
    let mut params = Vec::with_capacity(parts);
    let mut need_rice2 = false;
    let mut idx = 0usize;
    for p in 0..parts {
        let count = if p == 0 { part_len - pred_order } else { part_len };
        let slice = &residuals[idx..idx + count];
        idx += count;
        let (k, bits) = best_rice_param(slice, 30);
        if bits == usize::MAX {
            params.push(None); // use raw escape
        } else {
            if k >= 15 {
                need_rice2 = true;
            }
            params.push(Some(k));
        }
    }

    let (method, param_bits, escape_val) = if need_rice2 {
        (1u64, 5u32, 31u64)
    } else {
        (0u64, 4u32, 15u64)
    };

    bw.write_bits(method, 2);
    bw.write_bits(porder as u64, 4);

    idx = 0;
    for (p, &opt_k) in params.iter().enumerate() {
        let count = if p == 0 { part_len - pred_order } else { part_len };
        let slice = &residuals[idx..idx + count];
        idx += count;
        match opt_k {
            Some(k) => {
                bw.write_bits(k as u64, param_bits);
                let mask = if k == 0 { 0u64 } else { (1u64 << k) - 1 };
                for &r in slice {
                    let u = zigzag_u64(r);
                    let q = u >> k;
                    let rem = u & mask;
                    bw.write_unary(q as u32);
                    if k > 0 {
                        bw.write_bits(rem, k);
                    }
                }
            }
            None => {
                // Unencoded binary escape
                let max_abs = slice.iter().fold(0i64, |m, &r| m.max(r.abs()));
                let raw_bits: u32 = if max_abs == 0 {
                    0
                } else {
                    let needed = 64 - (max_abs as u64).leading_zeros() + 1;
                    if needed > 31 {
                        return false;
                    }
                    needed
                };
                bw.write_bits(escape_val, param_bits);
                bw.write_bits(raw_bits as u64, 5);
                if raw_bits > 0 {
                    for &r in slice {
                        bw.write_signed(r, raw_bits);
                    }
                }
            }
        }
    }
    true
}
