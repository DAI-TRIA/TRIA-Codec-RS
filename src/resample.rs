// TRIA Toolbox Codec - Pure-Rust Band-Limited Windowed-Sinc Resampler
// License: Apache-2.0 (Copyright 2026 DAI0654-TRIA)
//
// Zero external crates, zero unsafe code.
// Converts arbitrary PCM sample rates (e.g., 48 / 88.2 / 96 / 176.4 / 192 kHz)
// cleanly to 44.1 kHz (or any target rate) with >85 dB stopband anti-aliasing
// via a precomputed Kaiser-windowed sinc kernel table.

use std::f64::consts::PI;

use crate::pcm::PcmBuffer;

/// Diagnostic summary returned when resampling occurs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResampleInfo {
    pub src_sample_rate: u32,
    pub dst_sample_rate: u32,
    pub src_frames: usize,
    pub dst_frames: usize,
    pub resampled: bool,
}

/// Zeroth-order modified Bessel function of the first kind, I0(x).
fn bessel_i0(x: f64) -> f64 {
    let ax = x.abs();
    let half_x_sq = 0.25 * ax * ax;
    let mut sum = 1.0f64;
    let mut term = 1.0f64;
    for k in 1..=32 {
        let kf = k as f64;
        term *= half_x_sq / (kf * kf);
        sum += term;
        if term < 1e-16 * sum {
            break;
        }
    }
    sum
}

/// Resample a `PcmBuffer` to `target_sample_rate` using a Kaiser-windowed sinc filter.
///
/// If `pcm.sample_rate == target_sample_rate`, returns a clone immediately with `resampled = false`.
/// Preserves channel count (1 or 2) and bit depth (16 or 24).
pub fn resample_pcm(pcm: &PcmBuffer, target_sample_rate: u32) -> Result<(PcmBuffer, ResampleInfo), String> {
    if target_sample_rate == 0 {
        return Err("target_sample_rate must be > 0".to_string());
    }
    let in_frames = pcm.num_frames();
    if pcm.sample_rate == target_sample_rate {
        let info = ResampleInfo {
            src_sample_rate: pcm.sample_rate,
            dst_sample_rate: target_sample_rate,
            src_frames: in_frames,
            dst_frames: in_frames,
            resampled: false,
        };
        return Ok((pcm.clone(), info));
    }
    if in_frames == 0 {
        let empty = PcmBuffer::new(target_sample_rate, pcm.channels, pcm.bits_per_sample, Vec::new())?;
        let info = ResampleInfo {
            src_sample_rate: pcm.sample_rate,
            dst_sample_rate: target_sample_rate,
            src_frames: 0,
            dst_frames: 0,
            resampled: true,
        };
        return Ok((empty, info));
    }

    let src_sr = pcm.sample_rate as f64;
    let dst_sr = target_sample_rate as f64;
    let step = src_sr / dst_sr; // input samples per output sample
    let out_frames = ((in_frames as f64) * (dst_sr / src_sr)).round().max(1.0) as usize;

    // Band-limited sinc cutoff relative to input sample rate:
    // Downsampling: place cutoff at 0.916 * (dst_sr / src_sr) so passband stays flat
    // past ~18.3 kHz (at 44.1 kHz out) and reaches >85 dB stopband rejection by Nyquist.
    // Upsampling: place cutoff at 0.94 of input Nyquist.
    let cutoff = if target_sample_rate < pcm.sample_rate {
        0.916 * (dst_sr / src_sr)
    } else {
        0.94
    };

    const HALF_CROSSINGS: usize = 32;
    const OVERSAMPLE: usize = 256;
    const BETA: f64 = 8.5;

    let half_m = HALF_CROSSINGS as f64;
    let inv_i0_beta = 1.0 / bessel_i0(BETA);
    let table_len = HALF_CROSSINGS * OVERSAMPLE + 2;
    let mut kernel = vec![0.0f64; table_len];
    for idx in 0..table_len {
        let u = (idx as f64) / (OVERSAMPLE as f64);
        if u == 0.0 {
            kernel[idx] = 1.0;
        } else if u < half_m {
            let sinc = (PI * u).sin() / (PI * u);
            let r = u / half_m;
            let win = bessel_i0(BETA * (1.0 - r * r).max(0.0).sqrt()) * inv_i0_beta;
            kernel[idx] = sinc * win;
        } else {
            kernel[idx] = 0.0;
        }
    }

    let radius = half_m / cutoff; // half-width in input samples
    let max_idx = (in_frames - 1) as isize;
    let in_planar = pcm.to_f64_planar();
    let chs = in_planar.len();
    let mut out_planar = vec![vec![0.0f64; out_frames]; chs];
    let os_f = OVERSAMPLE as f64;
    let scale_u = cutoff * os_f;

    if chs == 2 {
        let in_l = &in_planar[0];
        let in_r = &in_planar[1];
        let (left_slice, right_slice) = out_planar.split_at_mut(1);
        let out_l = &mut left_slice[0];
        let out_r = &mut right_slice[0];

        for o in 0..out_frames {
            let center = (o as f64) * step;
            let start = ((center - radius).ceil() as isize).max(0);
            let end = ((center + radius).floor() as isize).min(max_idx);
            let mut acc_l = 0.0f64;
            let mut acc_r = 0.0f64;
            let mut w_sum = 0.0f64;

            let mut i = start;
            while i <= end {
                let dist = (center - (i as f64)).abs();
                let pos = dist * scale_u;
                let idx = pos as usize;
                if idx + 1 < table_len {
                    let frac = pos - (idx as f64);
                    let w = kernel[idx] + frac * (kernel[idx + 1] - kernel[idx]);
                    let iu = i as usize;
                    acc_l += in_l[iu] * w;
                    acc_r += in_r[iu] * w;
                    w_sum += w;
                }
                i += 1;
            }
            if w_sum.abs() > 1e-12 {
                let inv = 1.0 / w_sum;
                out_l[o] = (acc_l * inv).clamp(-1.0, 1.0);
                out_r[o] = (acc_r * inv).clamp(-1.0, 1.0);
            }
        }
    } else {
        let in_c = &in_planar[0];
        let out_c = &mut out_planar[0];
        for o in 0..out_frames {
            let center = (o as f64) * step;
            let start = ((center - radius).ceil() as isize).max(0);
            let end = ((center + radius).floor() as isize).min(max_idx);
            let mut acc = 0.0f64;
            let mut w_sum = 0.0f64;

            let mut i = start;
            while i <= end {
                let dist = (center - (i as f64)).abs();
                let pos = dist * scale_u;
                let idx = pos as usize;
                if idx + 1 < table_len {
                    let frac = pos - (idx as f64);
                    let w = kernel[idx] + frac * (kernel[idx + 1] - kernel[idx]);
                    acc += in_c[i as usize] * w;
                    w_sum += w;
                }
                i += 1;
            }
            if w_sum.abs() > 1e-12 {
                out_c[o] = (acc / w_sum).clamp(-1.0, 1.0);
            }
        }
    }

    let out_pcm = PcmBuffer::from_f64_planar(target_sample_rate, pcm.bits_per_sample, &out_planar)?;
    let info = ResampleInfo {
        src_sample_rate: pcm.sample_rate,
        dst_sample_rate: target_sample_rate,
        src_frames: in_frames,
        dst_frames: out_frames,
        resampled: true,
    };
    Ok((out_pcm, info))
}
