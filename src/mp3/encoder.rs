// TRIA Toolbox Codec - Pure-Rust MPEG-1 Layer III (MP3) Encoder
// License: Apache-2.0 (Copyright 2026 DAI0654-TRIA)
//
// Standards-compliant MPEG-1 Layer III CBR encoder (44.1 kHz, mono/stereo,
// 128/192/320 kbps) using TRIA N6 & Multi-Beat Balanced Ternary (`Beat2`/`Beat3`) for:
// - 3-beat temporal transient detection & Long -> Start -> Short -> Stop block switching
// - 3-beat temporal demand & ISO bit reservoir (`main_data_begin`, up to 511 bytes)
// - Spectral-flatness tonality + Bark simultaneous masking model
// - Closed-loop Outer Loop (measured quantization noise vs masking threshold) for BOTH Long & Short scalefactors
// - N6 stereo mode selection (LR vs Mid-Side Joint Stereo) & ternary rate control

use std::f64::consts::PI;

use crate::bitstream::BitWriter;
use crate::metadata::encode_id3v24;
use crate::mp3::huffman::{
    encode_big_values, encode_count1, measure_count1_bits, select_best_table,
};
use crate::mp3::tables::{
    alias_cs_ca, ath_db, build_analysis_window_c, build_imdct_windows, SFB_LONG, SFB_SHORT,
    SLEN1_TABLE, SLEN2_TABLE,
};
use crate::mp3::{Mp3EncodeConfig, Mp3EncodeStats};
use crate::mp3::Mp3FluctuationMode;
use crate::n6::{white_noise_matched, TernaryPinkOsc, 
    compare_cost_trit, n6_consensus, n6_vote3, quantize_beat2_f64, quantize_beat3_f64,
    quantize_trit_f64, Beat3, Trit,
};
use crate::pcm::PcmBuffer;

const SAMPLES_PER_FRAME: usize = 1152;
const GRANULE_SAMPLES: usize = 576;
const MAX_RESERVOIR_BYTES: usize = 511;
const MAX_OUTER_ITERS: usize = 6;

/// Encoder state for one channel (polyphase FIFO + previous granule subbands).
struct ChannelState {
    fifo: [f64; 512],
    prev_sb: [[f64; 18]; 32],
}

impl ChannelState {
    fn new() -> Self {
        Self {
            fifo: [0.0; 512],
            prev_sb: [[0.0; 18]; 32],
        }
    }
}

/// Precomputed encoder tables.
struct EncoderTables {
    win_c: [f64; 512],
    ana_cos: [[f64; 64]; 32],
    mdct36_cos: [[f64; 36]; 18],
    mdct12_cos: [[f64; 12]; 6],
    win_long: [[f64; 36]; 4],
    win_short: [f64; 12],
    alias_cs: [f64; 8],
    alias_ca: [f64; 8],
    sfb_ath_long: [f64; 22],
    sfb_ath_short: [f64; 13],
    pow43: Vec<f64>,
}

impl EncoderTables {
    fn new(sample_rate: u32) -> Self {
        let win_c = build_analysis_window_c();
        let mut ana_cos = [[0.0f64; 64]; 32];
        for k in 0..32 {
            for i in 0..64 {
                ana_cos[k][i] = ((2 * k + 1) as f64 * (i as f64 - 16.0) * PI / 64.0).cos();
            }
        }

        // Forward 36-point MDCT basis (exact inverse of decoder IMDCT: 1/9 scaling).
        let mut mdct36_cos = [[0.0f64; 36]; 18];
        for k in 0..18 {
            for n in 0..36 {
                mdct36_cos[k][n] =
                    (1.0 / 9.0) * (PI / 18.0 * (n as f64 + 0.5 + 9.0) * (k as f64 + 0.5)).cos();
            }
        }

        // Forward 12-point Short MDCT basis (exact inverse of decoder 12-pt IMDCT: 1/3 scaling).
        let mut mdct12_cos = [[0.0f64; 12]; 6];
        for k in 0..6 {
            for n in 0..12 {
                mdct12_cos[k][n] =
                    (1.0 / 3.0) * (PI / 6.0 * (n as f64 + 0.5 + 3.0) * (k as f64 + 0.5)).cos();
            }
        }

        let (win_long, win_short) = build_imdct_windows();
        let (alias_cs, alias_ca) = alias_cs_ca();

        let sr_idx = match sample_rate {
            44100 => 0,
            48000 => 1,
            32000 => 2,
            _ => 0,
        };
        let sfb_l = &SFB_LONG[sr_idx];
        let mut sfb_ath_long = [0.0f64; 22];
        for b in 0..22 {
            let mid_line = 0.5 * ((sfb_l[b] + sfb_l[b + 1]) as f64);
            let freq_hz = mid_line * (sample_rate as f64) / 1152.0;
            let db = ath_db(freq_hz) - 96.0;
            sfb_ath_long[b] = 10.0f64.powf(db / 10.0).max(1e-14);
        }

        let sfb_s = &SFB_SHORT[sr_idx];
        let mut sfb_ath_short = [0.0f64; 13];
        for b in 0..13 {
            let mid_line = 0.5 * ((sfb_s[b] + sfb_s[b + 1]) as f64);
            let freq_hz = mid_line * (sample_rate as f64) / 384.0;
            let db = ath_db(freq_hz) - 96.0;
            sfb_ath_short[b] = 10.0f64.powf(db / 10.0).max(1e-14);
        }

        // Lookup table for |is|^(4/3) (0..=8191) for fast exact outer-loop distortion measurement
        let mut pow43 = Vec::with_capacity(8192);
        for i in 0..8192usize {
            pow43.push((i as f64).powf(4.0 / 3.0));
        }

        Self {
            win_c,
            ana_cos,
            mdct36_cos,
            mdct12_cos,
            win_long,
            win_short,
            alias_cs,
            alias_ca,
            sfb_ath_long,
            sfb_ath_short,
            pow43,
        }
    }
}

/// Encoded granule data for one channel.
#[derive(Clone)]
struct EncodedGranule {
    part2_3_length: usize,
    big_values: usize,
    global_gain: u8,
    scalefac_compress: u8,
    scalefac_l: [u8; 21],
    scalefac_s: [[u8; 3]; 12],
    block_type: u8, // 0=Long, 1=Start, 2=Short, 3=Stop
    region0_count: u8,
    region1_count: u8,
    table_select: [usize; 3],
    preflag: bool,
    count1table_select: u8,
    r0_end: usize,
    r1_end: usize,
    count1_end: usize,
    is_vals: [i32; 576],
}

impl Default for EncodedGranule {
    fn default() -> Self {
        Self {
            part2_3_length: 0,
            big_values: 0,
            global_gain: 210,
            scalefac_compress: 0,
            scalefac_l: [0; 21],
            scalefac_s: [[0; 3]; 12],
            block_type: 0,
            region0_count: 0,
            region1_count: 0,
            table_select: [0; 3],
            preflag: false,
            count1table_select: 0,
            r0_end: 0,
            r1_end: 0,
            count1_end: 0,
            is_vals: [0; 576],
        }
    }
}

/// Precompute valid MPEG-1 Layer III block-type schedule (`0=Long, 1=Start, 2=Short, 3=Stop`)
/// and per-granule 3-beat transient demand scores using temporal context `[g-1, g, g+1]`.
fn plan_block_types_and_demands(
    pcm: &PcmBuffer,
    scale_pcm: f64,
    num_frames: usize,
    allow_short: bool,
    stats: &mut Mp3EncodeStats,
) -> (Vec<u8>, Vec<Beat3>) {
    let n_granules = num_frames * 2;
    let mut btypes = vec![0u8; n_granules];
    let mut gr_demands = vec![Beat3::ZERO; n_granules];

    let nch = pcm.channels as usize;
    let total_samples = pcm.num_frames();

    // 1. Measure 3 sub-window (192-sample) energies and total energy per granule.
    let mut gr_sub_e = vec![[0.0f64; 3]; n_granules];
    let mut gr_tot_e = vec![0.0f64; n_granules];
    let mut gr_peak = vec![0.0f64; n_granules];

    for g in 0..n_granules {
        let base = g * GRANULE_SAMPLES;
        let mut tot = 0.0f64;
        let mut pk = 0.0f64;
        for w in 0..3 {
            let mut ew = 0.0f64;
            for i in 0..192 {
                let s_idx = base + w * 192 + i;
                if s_idx < total_samples {
                    for ch in 0..nch {
                        let x = (pcm.samples[s_idx * nch + ch] as f64) * scale_pcm;
                        let ax = x.abs();
                        if ax > pk {
                            pk = ax;
                        }
                        ew += x * x;
                    }
                }
            }
            ew /= (192 * nch) as f64;
            gr_sub_e[g][w] = ew;
            tot += ew;
        }
        gr_tot_e[g] = tot / 3.0;
        gr_peak[g] = pk;
    }

    // 2. Detect transients with 3-granule temporal context + N6 ternary voting.
    let mut want_short = vec![false; n_granules];
    let floor = 1e-8f64;

    for g in 0..n_granules {
        let e = gr_sub_e[g];
        let e_max = e[0].max(e[1]).max(e[2]);
        let e_min = e[0].min(e[1]).min(e[2]);
        let prev_e = if g > 0 { gr_tot_e[g - 1] } else { 0.0 };
        let next_e = if g + 1 < n_granules {
            gr_tot_e[g + 1]
        } else {
            0.0
        };

        let intra_ratio = (e_max + floor) / (e_min + floor);
        let prev_ratio = (e_max + floor) / (prev_e + floor);
        let level_ok = gr_peak[g] > 0.04;

        let d_val = if gr_peak[g] < 1e-4 {
            -13i8
        } else if gr_peak[g] < 0.015 {
            -9i8
        } else {
            let jump_db = 10.0 * prev_ratio.log10();
            let intra_db = 10.0 * intra_ratio.log10();
            let steady_damp = if prev_e > 1e-4 && next_e > 1e-4 && prev_ratio < 3.0 {
                -2.0
            } else {
                0.0
            };
            let raw_score = (jump_db - 6.0) * 0.45 + (intra_db - 6.0) * 0.35 + steady_damp;
            quantize_beat3_f64(raw_score, 1.5).value()
        };
        gr_demands[g] = Beat3::from_i8(d_val);

        if allow_short {
            let t_intra = quantize_trit_f64(intra_ratio.log10() - 1.0, 0.25);
            let t_prev = quantize_trit_f64(prev_ratio.log10() - 1.0, 0.25);
            let t_lvl = if level_ok { Trit::Pos } else { Trit::Neg };
            let dec = n6_vote3(t_intra, t_prev, t_lvl);
            stats.n6_transient.record(dec);
            if dec == Trit::Pos && g >= 1 && g + 1 < n_granules && level_ok {
                want_short[g] = true;
            }
        }
    }

    if !allow_short {
        return (btypes, gr_demands);
    }

    // 3. Build strictly valid ISO/IEC 11172-3 transitions: Long(0)->Start(1)->Short(2)...->Stop(3)->Long(0).
    let mut g = 0usize;
    while g < n_granules {
        if want_short[g] {
            if g >= 1 && btypes[g - 1] == 0 {
                btypes[g - 1] = 1; // Start
                if gr_demands[g - 1].value() > -6 && gr_tot_e[g - 1] < gr_tot_e[g] * 0.1 {
                    gr_demands[g - 1] = Beat3::from_i8(-9);
                }
                while g < n_granules - 1 && want_short[g] {
                    btypes[g] = 2; // Short
                    gr_demands[g] = Beat3::from_i8(13);
                    g += 1;
                }
                if g < n_granules {
                    btypes[g] = 3; // Stop
                    if gr_demands[g].value() < 4 {
                        gr_demands[g] = Beat3::from_i8(6);
                    }
                    g += 1;
                }
                continue;
            }
        }
        g += 1;
    }

    (btypes, gr_demands)
}

/// Encode PCM into standard MPEG-1 Layer III CBR MP3.
pub fn encode(pcm: &PcmBuffer, cfg: &Mp3EncodeConfig) -> Result<(Vec<u8>, Mp3EncodeStats), String> {
    if pcm.channels == 0 || pcm.channels > 2 {
        return Err(format!("MP3 encoder supports 1 or 2 channels, got {}", pcm.channels));
    }
    if pcm.bits_per_sample != 16 && pcm.bits_per_sample != 24 {
        return Err(format!(
            "MP3 encoder supports 16 or 24 bit PCM, got {}",
            pcm.bits_per_sample
        ));
    }
    let sr_idx = match pcm.sample_rate {
        44100 => 0usize,
        48000 => 1usize,
        32000 => 2usize,
        _ => {
            return Err(format!(
                "MP3 encoder supports 44100, 48000, or 32000 Hz (MPEG-1), got {} Hz",
                pcm.sample_rate
            ))
        }
    };

    let nch = pcm.channels as usize;
    let bitrate_kbps = cfg.bitrate.as_kbps();
    let bitrate_idx = cfg.bitrate.header_index();
    let tables = EncoderTables::new(pcm.sample_rate);
    let scale_pcm = 1.0 / ((1i64 << (pcm.bits_per_sample - 1)) as f64);

    let total_samples = pcm.num_frames();
    let pad_tail = SAMPLES_PER_FRAME;
    let num_frames = (total_samples + pad_tail + SAMPLES_PER_FRAME - 1) / SAMPLES_PER_FRAME;

    let side_info_bytes = if nch == 1 { 17usize } else { 32usize };
    let base_frame_bytes = ((144_000u64 * (bitrate_kbps as u64)) / (pcm.sample_rate as u64)) as usize;
    let rem_per_frame = (144_000u64 * (bitrate_kbps as u64)) % (pcm.sample_rate as u64);

    let mut stats = Mp3EncodeStats::default();
    let mut temporal_pink_center = TernaryPinkOsc::new(0x5452_4941_0000);
    let mut temporal_pink = [TernaryPinkOsc::new(0x5452_4941_0001), TernaryPinkOsc::new(0x5452_4941_0002)];
    let (block_types, gr_demands) =
        plan_block_types_and_demands(pcm, scale_pcm, num_frames, cfg.allow_short_blocks, &mut stats);

    let mut states = [ChannelState::new(), ChannelState::new()];
    let mut pad_accum = 0u64;

    let mut frame_headers: Vec<Vec<u8>> = Vec::with_capacity(num_frames);
    let mut frame_slots: Vec<usize> = Vec::with_capacity(num_frames);
    let mut main_stream: Vec<u8> = Vec::with_capacity(num_frames * base_frame_bytes);
    let mut res_bytes: usize = 0;
    let mut prev_stereo_trit = Trit::Hold;

    for f in 0..num_frames {
        let padding = if rem_per_frame > 0 {
            pad_accum += rem_per_frame;
            if pad_accum >= (pcm.sample_rate as u64) {
                pad_accum -= pcm.sample_rate as u64;
                1usize
            } else {
                0usize
            }
        } else {
            0usize
        };
        let frame_bytes = base_frame_bytes + padding;
        let slot_bytes = frame_bytes - 4 - side_info_bytes;
        let slot_bits = slot_bytes * 8;

        let gr_btypes = [block_types[f * 2], block_types[f * 2 + 1]];
        for &bt in &gr_btypes {
            if bt == 2 {
                stats.short_granules += 1;
            }
        }

        // 1. Polyphase analysis + MDCT (Long/Start/Short/Stop)
        let mut mdct_gr = [[[0.0f64; 576]; 2]; 2];
        for gr in 0..2 {
            let start_sample = f * SAMPLES_PER_FRAME + gr * GRANULE_SAMPLES;
            for ch in 0..nch {
                let mut pcm_buf = [0.0f64; GRANULE_SAMPLES];
                for i in 0..GRANULE_SAMPLES {
                    let s_idx = start_sample + i;
                    if s_idx < total_samples {
                        pcm_buf[i] = (pcm.samples[s_idx * nch + ch] as f64) * scale_pcm;
                    }
                }
                analyze_granule(
                    &pcm_buf,
                    gr_btypes[gr],
                    sr_idx,
                    &mut states[ch],
                    &tables,
                    &mut mdct_gr[gr][ch],
                );
            }
        }

        // 2. N6 ternary unified stereo & fluctuation routing:
        //    -1 (Neg)  -> LR independent + independent 1/f
        //     0 (Hold) -> LR gain-coupled + localization-linked 1/f
        //    +1 (Pos)  -> MS Joint Stereo + fixed deadzone
        let stereo_trit = if nch == 2 && cfg.allow_ms_stereo {
            let dec = decide_stereo_n6(&mdct_gr, prev_stereo_trit);
            prev_stereo_trit = dec;
            stats.n6_stereo.record(dec);
            dec
        } else {
            Trit::Hold
        };
        let use_ms = nch == 2 && cfg.allow_ms_stereo && stereo_trit == Trit::Pos;
        let (frame_fluct, frame_gain_coupling) = match cfg.fluctuation_mode {
            Mp3FluctuationMode::TernaryAdaptive => match stereo_trit {
                Trit::Neg => (Mp3FluctuationMode::TernaryPinkIndep, false),
                Trit::Hold => (Mp3FluctuationMode::TernaryPinkLinked, cfg.allow_gain_coupling),
                Trit::Pos => (Mp3FluctuationMode::Fixed, false),
            },
            other => (other, cfg.allow_gain_coupling),
        };

        if nch == 2 {
            if use_ms {
                stats.ms_stereo_frames += 1;
                let inv_sqrt2 = 1.0 / 2.0f64.sqrt();
                for gr in 0..2 {
                    for i in 0..576 {
                        let l = mdct_gr[gr][0][i];
                        let r = mdct_gr[gr][1][i];
                        mdct_gr[gr][0][i] = (l + r) * inv_sqrt2;
                        mdct_gr[gr][1][i] = (l - r) * inv_sqrt2;
                    }
                }
            } else {
                stats.lr_stereo_frames += 1;
            }
        }

        // 3. 3-Beat Ternary Bit Reservoir budget calculation
        let mdb_bytes = if cfg.allow_bit_reservoir { res_bytes } else { 0 };
        stats.max_reservoir_bytes = stats.max_reservoir_bytes.max(mdb_bytes);

        let d0 = gr_demands[f * 2].value();
        let d1 = gr_demands[f * 2 + 1].value();
        let frame_d3 = if d0 >= 9 || d1 >= 9 {
            d0.max(d1)
        } else {
            ((d0 as i16 + d1 as i16) / 2) as i8
        };
        stats.mb_reservoir.record_val(frame_d3);

        let max_frame_bits = ((mdb_bytes + slot_bytes) * 8).saturating_sub(7);
        let frame_target_bits = if !cfg.allow_bit_reservoir {
            slot_bits.saturating_sub(7)
        } else if frame_d3 <= -12 {
            (slot_bits / 10).min(max_frame_bits)
        } else if frame_d3 < 0 {
            let save_frac = 0.38 * ((-frame_d3) as f64 / 13.0);
            ((slot_bits as f64 * (1.0 - save_frac)) as usize).min(max_frame_bits)
        } else if frame_d3 > 0 {
            let res_bits = mdb_bytes * 8;
            let pull_frac = if gr_btypes[0] == 2 || gr_btypes[1] == 2 {
                0.92
            } else {
                0.78 * (frame_d3 as f64 / 13.0)
            };
            let extra = (res_bits as f64 * pull_frac) as usize;
            (slot_bits + extra).min(max_frame_bits)
        } else {
            slot_bits.min(max_frame_bits)
        };

        let mut weights = [[1.0f64; 2]; 2];
        let mut sum_w = 0.0f64;
        for gr in 0..2 {
            let b_boost = match gr_btypes[gr] {
                2 => 1.60,
                3 => 1.15,
                _ => 1.0,
            };
            let d_gr = gr_demands[f * 2 + gr].value();
            let d_boost = 1.0 + 0.03 * (d_gr as f64);
            let mut e_pres_ch = [0.0f64; 2];
            for ch in 0..nch {
                let mut e = 0.0f64;
                let mut e_pres = 0.0f64;
                for i in 0..576 {
                    let sq = mdct_gr[gr][ch][i] * mdct_gr[gr][ch][i];
                    e += sq;
                    if (26..209).contains(&i) {
                        e_pres += sq;
                    }
                }
                e_pres_ch[ch] = e_pres;
                let e_eff = e + 2.5 * e_pres;
                let w = ((e_eff + 1e-9).powf(0.30) * b_boost * d_boost.max(0.25)).max(0.05);
                weights[gr][ch] = w;
            }
            // In MS frames, protect Side 1-8 kHz stereo imaging from being starved by heavy Mid bass
            if nch == 2 && use_ms && e_pres_ch[1] >= 0.04 * (e_pres_ch[0] + 1e-12) {
                let min_side_w = weights[gr][0] * 0.32;
                if weights[gr][1] < min_side_w {
                    weights[gr][1] = min_side_w;
                }
            }
            for ch in 0..nch {
                sum_w += weights[gr][ch];
            }
        }

        let mut budgets = [[0usize; 2]; 2];
        let mut alloc_sum = 0usize;
        for gr in 0..2 {
            for ch in 0..nch {
                let b = ((frame_target_bits as f64) * (weights[gr][ch] / sum_w)) as usize;
                budgets[gr][ch] = b.min(4095);
                alloc_sum += budgets[gr][ch];
            }
        }
        if alloc_sum < frame_target_bits {
            let rem = frame_target_bits - alloc_sum;
            budgets[0][0] = (budgets[0][0] + rem).min(4095);
        }

        // 4. Closed-loop quantization + Huffman planning per granule-channel
        let mut encoded = [
            [EncodedGranule::default(), EncodedGranule::default()],
            [EncodedGranule::default(), EncodedGranule::default()],
        ];
        let mut unused_bits = 0usize;
        let mut total_part2_3 = 0usize;
        for gr in 0..2 {
            let gran_idx = f * 2 + gr;
            let t_center = temporal_pink_center.next_f64();
            let t_indep = [temporal_pink[0].next_f64(), temporal_pink[1].next_f64()];
            // Compute per-line Center coherence weight c in [0, 1] for L/C/R localization-linked 1/f.
            let mut center_w = [1.0f64; 576];
            if nch == 2 {
                if use_ms {
                    // Mid (ch=0) is pure Center (1.0); Side (ch=1) is pure stereo difference (0.0).
                    center_w = [1.0f64; 576];
                } else {
                    for i in 0..576 {
                        let l = mdct_gr[gr][0][i];
                        let r = mdct_gr[gr][1][i];
                        if l * r > 0.0 {
                            let denom = l.abs() + r.abs();
                            let diff = (l - r).abs();
                            center_w[i] = (1.0 - diff / denom).clamp(0.0, 1.0);
                        } else {
                            center_w[i] = 0.0;
                        }
                    }
                }
            }
            let gr_start_bits = total_part2_3;
            let gr_start_unused = unused_bits;
            for ch in 0..nch {
                let hard_rem = max_frame_bits.saturating_sub(total_part2_3);
                let target = (budgets[gr][ch] + unused_bits).min(4095).min(hard_rem);
                let ch_center_w: Option<&[f64; 576]> = if nch == 2 && !use_ms {
                    Some(&center_w)
                } else {
                    None
                };
                let is_side_channel = nch == 2 && use_ms && ch == 1;
                let g = encode_granule_channel(
                    &mdct_gr[gr][ch],
                    gr_btypes[gr],
                    sr_idx,
                    bitrate_kbps,
                    target,
                    cfg.allow_multibeat_scalefac,
                    cfg.preserve_detail,
                    cfg.allow_deadzone_feedback,
                    cfg.allow_adaptive_bandwidth,
                    frame_fluct,
                    gran_idx,
                    ch,
                    is_side_channel,
                    t_center,
                    t_indep[ch],
                    ch_center_w,
                    &tables,
                    &mut stats,
                );
                unused_bits = target.saturating_sub(g.part2_3_length);
                total_part2_3 += g.part2_3_length;
                encoded[gr][ch] = g;
            }
            // N6 ternary L/R global_gain & center-band scalefactor coupling on LR Long granules
            if nch == 2 && !use_ms && gr_btypes[gr] == 0 && frame_gain_coupling {
                let gr_budget = (budgets[gr][0] + budgets[gr][1] + gr_start_unused)
                    .min(max_frame_bits.saturating_sub(gr_start_bits));
                if let Some((c0, c1)) = couple_stereo_granule_lr(
                    &mdct_gr[gr][0],
                    &mdct_gr[gr][1],
                    &encoded[gr][0],
                    &encoded[gr][1],
                    &center_w,
                    sr_idx,
                    bitrate_kbps,
                    gr_budget,
                    cfg.preserve_detail,
                    cfg.allow_adaptive_bandwidth,
                    frame_fluct,
                    gran_idx,
                    t_center,
                    t_indep,
                    &mut stats,
                ) {
                    let used = c0.part2_3_length + c1.part2_3_length;
                    encoded[gr][0] = c0;
                    encoded[gr][1] = c1;
                    total_part2_3 = gr_start_bits + used;
                    unused_bits = gr_budget.saturating_sub(used);
                    stats.coupled_lr_granules += 1;
                }
            }
        }

        // 5. Pack header + side info & main data into reservoir stream
        let hdr_side = pack_frame_header_and_side_info(
            bitrate_idx,
            sr_idx as u8,
            padding as u8,
            nch,
            use_ms,
            mdb_bytes,
            &encoded,
        );
        let mut frame_main = pack_frame_main_data(nch, &encoded)?;

        let is_last = f + 1 == num_frames;
        let min_used = if !cfg.allow_bit_reservoir {
            slot_bytes
        } else if is_last {
            mdb_bytes + slot_bytes
        } else {
            (mdb_bytes + slot_bytes).saturating_sub(MAX_RESERVOIR_BYTES)
        };
        if frame_main.len() > mdb_bytes + slot_bytes {
            return Err(format!(
                "internal MP3 reservoir overflow: used {} > avail {}",
                frame_main.len(),
                mdb_bytes + slot_bytes
            ));
        }
        if frame_main.len() < min_used {
            frame_main.resize(min_used, 0);
        }
        let used_bytes = frame_main.len();
        res_bytes = if cfg.allow_bit_reservoir {
            mdb_bytes + slot_bytes - used_bytes
        } else {
            0
        };

        frame_headers.push(hdr_side);
        frame_slots.push(slot_bytes);
        main_stream.extend_from_slice(&frame_main);
        stats.frames += 1;
    }

    // Pass 2: Slice continuous main_stream into fixed-size frame slots
    let total_slot_bytes: usize = frame_slots.iter().sum();
    if main_stream.len() != total_slot_bytes {
        return Err(format!(
            "internal MP3 reservoir stream mismatch: main={} slots={}",
            main_stream.len(),
            total_slot_bytes
        ));
    }

    let mut out = Vec::with_capacity(num_frames * (base_frame_bytes + 1) + 256);
    if let Some(ref meta) = cfg.metadata {
        if !meta.is_empty() {
            out.extend_from_slice(&encode_id3v24(meta));
        }
    }

    let mut cursor = 0usize;
    for f in 0..num_frames {
        out.extend_from_slice(&frame_headers[f]);
        let sl = frame_slots[f];
        out.extend_from_slice(&main_stream[cursor..cursor + sl]);
        cursor += sl;
    }

    stats.total_bytes = out.len();
    Ok((out, stats))
}

/// 32-band polyphase analysis + frequency inversion + MDCT (Long/Start/Short/Stop) + alias-reduction/reorder.
fn analyze_granule(
    samples: &[f64],
    block_type: u8,
    sr_idx: usize,
    state: &mut ChannelState,
    tables: &EncoderTables,
    mdct_out: &mut [f64; 576],
) {
    let mut sb_curr = [[0.0f64; 18]; 32];

    for ss in 0..18 {
        for i in (32..512).rev() {
            state.fifo[i] = state.fifo[i - 32];
        }
        let offset = ss * 32;
        for j in 0..32 {
            state.fifo[31 - j] = samples[offset + j];
        }

        let mut y = [0.0f64; 64];
        for i in 0..64 {
            let mut sum = 0.0f64;
            for j in 0..8 {
                let idx = i + 64 * j;
                sum += tables.win_c[idx] * state.fifo[idx];
            }
            y[i] = sum;
        }

        for sb in 0..32 {
            let mut sum = 0.0f64;
            let row = &tables.ana_cos[sb];
            for i in 0..64 {
                sum += row[i] * y[i];
            }
            if (sb & 1) == 1 && (ss & 1) == 1 {
                sum = -sum;
            }
            sb_curr[sb][ss] = sum;
        }
    }

    if block_type == 2 {
        let mut x_short = [[[0.0f64; 6]; 3]; 32];
        for sb in 0..32 {
            let mut buf = [0.0f64; 36];
            for i in 0..18 {
                buf[i] = state.prev_sb[sb][i];
                buf[i + 18] = sb_curr[sb][i];
            }
            state.prev_sb[sb] = sb_curr[sb];

            for w in 0..3 {
                let start = 6 + w * 6;
                let mut win_buf = [0.0f64; 12];
                for n in 0..12 {
                    win_buf[n] = buf[start + n] * tables.win_short[n];
                }
                for k in 0..6 {
                    let mut sum = 0.0f64;
                    let row = &tables.mdct12_cos[k];
                    for n in 0..12 {
                        sum += win_buf[n] * row[n];
                    }
                    x_short[sb][w][k] = sum;
                }
            }
        }

        let sfb_s = &SFB_SHORT[sr_idx];
        let mut dst = 0usize;
        for sfb in 0..13 {
            let s_lo = sfb_s[sfb];
            let s_hi = sfb_s[sfb + 1];
            for w in 0..3 {
                for f in s_lo..s_hi {
                    let sb = f / 6;
                    let k = f % 6;
                    mdct_out[dst] = x_short[sb][w][k];
                    dst += 1;
                }
            }
        }
    } else {
        let win = &tables.win_long[block_type as usize];
        for sb in 0..32 {
            let mut buf = [0.0f64; 36];
            for i in 0..18 {
                buf[i] = state.prev_sb[sb][i] * win[i];
                buf[i + 18] = sb_curr[sb][i] * win[i + 18];
            }
            state.prev_sb[sb] = sb_curr[sb];

            let base = sb * 18;
            for k in 0..18 {
                let mut sum = 0.0f64;
                let row = &tables.mdct36_cos[k];
                for n in 0..36 {
                    sum += buf[n] * row[n];
                }
                mdct_out[base + k] = sum;
            }
        }

        for sb in 0..31 {
            let base_lo = sb * 18;
            let base_hi = (sb + 1) * 18;
            for i in 0..8 {
                let bu = mdct_out[base_lo + 17 - i];
                let bd = mdct_out[base_hi + i];
                let cs = tables.alias_cs[i];
                let ca = tables.alias_ca[i];
                mdct_out[base_lo + 17 - i] = bu * cs + bd * ca;
                mdct_out[base_hi + i] = bd * cs - bu * ca;
            }
        }
    }
}

/// N6 ternary stereo gate: decides Mid-Side Joint Stereo (+1) vs LR Stereo (-1 / 0 hold).
fn decide_stereo_n6(mdct_gr: &[[[f64; 576]; 2]; 2], prev: Trit) -> Trit {
    let mut sum_ll = 0.0f64;
    let mut sum_rr = 0.0f64;
    let mut sum_lr = 0.0f64;
    let mut sum_m = 0.0f64;
    let mut sum_s = 0.0f64;

    for gr in 0..2 {
        for i in 0..576 {
            let l = mdct_gr[gr][0][i];
            let r = mdct_gr[gr][1][i];
            sum_ll += l * l;
            sum_rr += r * r;
            sum_lr += l * r;
            let m = l + r;
            let s = l - r;
            sum_m += m * m;
            sum_s += s * s;
        }
    }

    let denom = (sum_ll * sum_rr).sqrt();
    if denom < 1e-12 {
        return Trit::Hold;
    }

    let corr = sum_lr.abs() / denom;
    let bal = 1.0 - (sum_ll - sum_rr).abs() / (sum_ll + sum_rr + 1e-12);
    let ms_conc = (sum_m - sum_s).abs() / (sum_m + sum_s + 1e-12);

    // Gentle ±0.05 hysteresis to prevent 26ms LR<->MS flip-flopping on borderline frames
    let hyst = match prev {
        Trit::Pos => 0.05,
        Trit::Neg => -0.05,
        Trit::Hold => 0.0,
    };
    let t_corr = quantize_trit_f64(corr - (0.55 - hyst), 0.15);
    let t_bal = quantize_trit_f64(bal - 0.60, 0.15);
    let t_conc = quantize_trit_f64(ms_conc - (0.35 - hyst), 0.15);

    n6_vote3(t_corr, t_bal, t_conc)
}

/// Smallest `scalefac_compress` index (0..15) whose `(slen1, slen2)` fits `(max_lo, max_hi)`.
fn pick_scalefac_compress(max_lo: u8, max_hi: u8, is_short: bool) -> (u8, usize) {
    let req_lo = if max_lo == 0 {
        0u8
    } else {
        (8 - max_lo.leading_zeros()) as u8
    };
    let req_hi = if max_hi == 0 {
        0u8
    } else {
        (8 - max_hi.leading_zeros()) as u8
    };
    let (n_lo, n_hi) = if is_short { (18usize, 18usize) } else { (11usize, 10usize) };
    let mut best_idx = 0u8;
    let mut best_bits = usize::MAX;
    for idx in 0..16usize {
        let s1 = SLEN1_TABLE[idx];
        let s2 = SLEN2_TABLE[idx];
        if s1 >= req_lo && s2 >= req_hi {
            let bits = n_lo * (s1 as usize) + n_hi * (s2 as usize);
            if bits < best_bits {
                best_bits = bits;
                best_idx = idx as u8;
            }
        }
    }
    (best_idx, best_bits)
}

/// Compute spectral-flatness tonality in `[0.0, 1.0]` (`1.0` = pure tone, `0.0` = flat noise).
fn band_tonality(xr: &[f64]) -> f64 {
    let n = xr.len();
    if n < 2 {
        return 0.5;
    }
    let mut sum_e = 0.0f64;
    let mut sum_log = 0.0f64;
    for &v in xr {
        let e = v * v + 1e-20;
        sum_e += e;
        sum_log += e.ln();
    }
    let arith = sum_e / (n as f64);
    let geom = (sum_log / (n as f64)).exp();
    let sfm = (geom / arith).clamp(1e-6, 1.0);
    // Low SFM (sharp spectral peak) => high tonality => tighter masking threshold
    ((-sfm.ln()) / 4.5).clamp(0.0, 1.0)
}

/// Perceptual distortion summary across all active scalefactor bands.
#[derive(Clone, Copy)]
struct PerceptualScore {
    over_bands: usize,
    max_nmr_db: f64,
    sum_excess_db: f64,
    mean_nmr_db: f64,
}

impl PerceptualScore {
    fn is_better_than(&self, other: &Self) -> bool {
        if self.over_bands != other.over_bands {
            return self.over_bands < other.over_bands;
        }
        if (self.sum_excess_db - other.sum_excess_db).abs() > 0.25 {
            return self.sum_excess_db < other.sum_excess_db;
        }
        if (self.max_nmr_db - other.max_nmr_db).abs() > 0.25 {
            return self.max_nmr_db < other.max_nmr_db;
        }
        self.mean_nmr_db < other.mean_nmr_db
    }
}

/// Evaluate exact per-band quantization distortion (NMR in dB) for Long/Start/Stop blocks.
fn eval_distortion_long(
    orig: &[f64; 576],
    g: &EncodedGranule,
    mask: &[f64; 21],
    sr_idx: usize,
    lp_line: usize,
    tables: &EncoderTables,
    nmr_out: &mut [f64; 21],
) -> PerceptualScore {
    let sfb = &SFB_LONG[sr_idx];
    let base_gain = 2.0f64.powf(0.25 * ((g.global_gain as f64) - 210.0));
    let mut over_bands = 0usize;
    let mut max_nmr = -100.0f64;
    let mut sum_excess = 0.0f64;
    let mut sum_nmr = 0.0f64;
    let mut active = 0usize;

    for b in 0..21 {
        let lo = sfb[b];
        let hi = sfb[b + 1].min(lp_line);
        if lo >= hi {
            nmr_out[b] = -100.0;
            continue;
        }
        let step = base_gain * 2.0f64.powf(-0.5 * (g.scalefac_l[b] as f64));
        let mut err = 0.0f64;
        for i in lo..hi {
            let q = g.is_vals[i];
            let deq = if q == 0 {
                0.0
            } else {
                let mag = tables.pow43[(q.unsigned_abs() as usize).min(8191)] * step;
                if q < 0 { -mag } else { mag }
            };
            let d = orig[i] - deq;
            err += d * d;
        }
        let nmr = 10.0 * ((err + 1e-18) / (mask[b] + 1e-18)).log10();
        nmr_out[b] = nmr;
        active += 1;
        sum_nmr += nmr;
        if nmr > max_nmr {
            max_nmr = nmr;
        }
        if nmr > 0.0 {
            over_bands += 1;
            sum_excess += nmr;
        }
    }

    PerceptualScore {
        over_bands,
        max_nmr_db: max_nmr,
        sum_excess_db: sum_excess,
        mean_nmr_db: sum_nmr / (active.max(1) as f64),
    }
}

/// Evaluate exact per-(band, sub-window) quantization distortion (NMR in dB) for Short blocks.
fn eval_distortion_short(
    orig: &[f64; 576],
    g: &EncodedGranule,
    mask: &[[f64; 3]; 12],
    sr_idx: usize,
    lp_line: usize,
    tables: &EncoderTables,
    nmr_out: &mut [[f64; 3]; 12],
) -> PerceptualScore {
    let sfb_s = &SFB_SHORT[sr_idx];
    let base_gain = 2.0f64.powf(0.25 * ((g.global_gain as f64) - 210.0));
    let mut over_bands = 0usize;
    let mut max_nmr = -100.0f64;
    let mut sum_excess = 0.0f64;
    let mut sum_nmr = 0.0f64;
    let mut active = 0usize;

    let mut line = 0usize;
    for b in 0..12 {
        let width = sfb_s[b + 1] - sfb_s[b];
        for w in 0..3 {
            let step = base_gain * 2.0f64.powf(-0.5 * (g.scalefac_s[b][w] as f64));
            let mut err = 0.0f64;
            let mut has_lines = false;
            for _ in 0..width {
                if line < lp_line {
                    has_lines = true;
                    let q = g.is_vals[line];
                    let deq = if q == 0 {
                        0.0
                    } else {
                        let mag = tables.pow43[(q.unsigned_abs() as usize).min(8191)] * step;
                        if q < 0 { -mag } else { mag }
                    };
                    let d = orig[line] - deq;
                    err += d * d;
                }
                line += 1;
            }
            if !has_lines {
                nmr_out[b][w] = -100.0;
                continue;
            }
            let nmr = 10.0 * ((err + 1e-18) / (mask[b][w] + 1e-18)).log10();
            nmr_out[b][w] = nmr;
            active += 1;
            sum_nmr += nmr;
            if nmr > max_nmr {
                max_nmr = nmr;
            }
            if nmr > 0.0 {
                over_bands += 1;
                sum_excess += nmr;
            }
        }
    }

    PerceptualScore {
        over_bands,
        max_nmr_db: max_nmr,
        sum_excess_db: sum_excess,
        mean_nmr_db: sum_nmr / (active.max(1) as f64),
    }
}

/// Inner loop: binary search `global_gain` so `part2_bits + part3_bits <= target_bits`.
#[allow(clippy::too_many_arguments)]
fn run_inner_loop(
    abs34: &[f64; 576],
    signs: &[bool; 576],
    block_type: u8,
    scalefac_compress: u8,
    scalefac_l: [u8; 21],
    scalefac_s: [[u8; 3]; 12],
    part2_bits: usize,
    target_bits: usize,
    sr_idx: usize,
    deadzone: Option<&[f64; 576]>,
    stats: &mut Mp3EncodeStats,
) -> Option<EncodedGranule> {
    let max_a34 = abs34.iter().fold(0.0f64, |m, &v| m.max(v));
    if max_a34 <= 1e-12 || target_bits <= part2_bits + 8 {
        return None;
    }
    let min_gain_f = 210.0 + (16.0 / 3.0) * (max_a34 / 8190.0).max(1e-12).log2();
    let min_gain = (min_gain_f.ceil() as i32).clamp(0, 255) as u8;
    let huff_budget = target_bits - part2_bits;

    let mut lo = min_gain as i32;
    let mut hi = 255i32;
    let mut best: Option<EncodedGranule> = None;

    while lo <= hi {
        let mid = (lo + hi) / 2;
        let cand = try_quantize_and_pack(
            abs34,
            signs,
            mid as u8,
            block_type,
            scalefac_compress,
            scalefac_l,
            scalefac_s,
            part2_bits,
            sr_idx,
            deadzone,
            stats,
        );
        let huff_used = cand.part2_3_length - part2_bits;
        let cmp = compare_cost_trit(huff_used as i64, huff_budget as i64, 4);
        stats.n6_bitalloc.record(cmp);

        if cand.part2_3_length <= target_bits {
            best = Some(cand);
            if cmp == Trit::Hold {
                break;
            }
            hi = mid - 1;
        } else {
            lo = mid + 1;
        }
    }
    best
}

/// Quantize a single granule-channel using spectral-flatness psychoacoustics and
/// a Closed-Loop Multi-Beat Ternary Outer Loop (for both Long and Short blocks).

/// N6 ternary adaptive bandwidth selector for 128 kbps Long blocks in preserve_detail mode.
/// Returns (lp_line, trit):
///   -1 (Neg)  -> 444 lines (~17.0 kHz): no significant real signal above 17 kHz; reclaim bits for core SNR
///    0 (Zero) -> 480 lines (~18.4 kHz): moderate 17.0–18.4 kHz energy, empty 18.4–19.6 kHz air band
///   +1 (Pos)  -> 512 lines (~19.6 kHz): real high-frequency air/shimmer present in 18.4–19.6 kHz
fn select_adaptive_lp_line_raw(e_core: f64, e_mid: f64, e_air: f64, max_all: f64, max_mid: f64, max_air: f64) -> (usize, Trit) {
    let air_ratio = e_air / (e_core + 1e-18);
    let mid_ratio = (e_mid + e_air) / (e_core + 1e-18);
    let air_pk = max_air / (max_all + 1e-12);
    let mid_pk = max_mid / (max_all + 1e-12);
    // N6 4-feature gate mapped to [-1, 0, +1]
    if air_ratio >= 5.0e-5 || air_pk >= 0.006 {
        (512, Trit::Pos)
    } else if mid_ratio >= 1.0e-5 || mid_pk >= 0.004 {
        (480, Trit::Hold)
    } else {
        (444, Trit::Neg)
    }
}

fn select_adaptive_lp_line(xr: &[f64; 576], stats: &mut Mp3EncodeStats) -> usize {
    let mut e_core = 0.0f64;
    let mut e_mid = 0.0f64;
    let mut e_air = 0.0f64;
    let mut max_all = 0.0f64;
    let mut max_mid = 0.0f64;
    let mut max_air = 0.0f64;
    for i in 0..444 {
        let a = xr[i].abs();
        e_core += a * a;
        if a > max_all { max_all = a; }
    }
    for i in 444..480 {
        let a = xr[i].abs();
        e_mid += a * a;
        if a > max_mid { max_mid = a; }
        if a > max_all { max_all = a; }
    }
    for i in 480..512 {
        let a = xr[i].abs();
        e_air += a * a;
        if a > max_air { max_air = a; }
        if a > max_all { max_all = a; }
    }
    let (lp, t) = select_adaptive_lp_line_raw(e_core, e_mid, e_air, max_all, max_mid, max_air);
    stats.n6_bandwidth.record(t);
    lp
}

fn select_adaptive_lp_line_stereo(xr_l: &[f64; 576], xr_r: &[f64; 576]) -> usize {
    let mut e_core = 0.0f64;
    let mut e_mid = 0.0f64;
    let mut e_air = 0.0f64;
    let mut max_all = 0.0f64;
    let mut max_mid = 0.0f64;
    let mut max_air = 0.0f64;
    for i in 0..444 {
        let al = xr_l[i].abs();
        let ar = xr_r[i].abs();
        e_core += al * al + ar * ar;
        let m = al.max(ar);
        if m > max_all { max_all = m; }
    }
    for i in 444..480 {
        let al = xr_l[i].abs();
        let ar = xr_r[i].abs();
        e_mid += al * al + ar * ar;
        let m = al.max(ar);
        if m > max_mid { max_mid = m; }
        if m > max_all { max_all = m; }
    }
    for i in 480..512 {
        let al = xr_l[i].abs();
        let ar = xr_r[i].abs();
        e_air += al * al + ar * ar;
        let m = al.max(ar);
        if m > max_air { max_air = m; }
        if m > max_all { max_all = m; }
    }
    select_adaptive_lp_line_raw(e_core, e_mid, e_air, max_all, max_mid, max_air).0
}

#[allow(clippy::too_many_arguments)]
fn encode_granule_channel(
    xr: &[f64; 576],
    block_type: u8,
    sr_idx: usize,
    bitrate_kbps: u32,
    target_bits: usize,
    allow_multibeat_scalefac: bool,
    preserve_detail: bool,
    allow_deadzone_feedback: bool,
    allow_adaptive_bandwidth: bool,
    fluctuation_mode: Mp3FluctuationMode,
    gran_idx: usize,
    ch: usize,
    is_side_channel: bool,
    temporal_center: f64,
    temporal_indep: f64,
    center_w: Option<&[f64; 576]>,
    tables: &EncoderTables,
    stats: &mut Mp3EncodeStats,
) -> EncodedGranule {
    let max_abs = xr.iter().fold(0.0f64, |m, &v| m.max(v.abs()));
    if max_abs < 1e-10 || target_bits < 16 {
        let mut z = EncodedGranule::default();
        z.block_type = block_type;
        return z;
    }

    let lp_line = if bitrate_kbps <= 128 {
        if preserve_detail && block_type == 0 {
            if allow_adaptive_bandwidth {
                select_adaptive_lp_line(xr, stats)
            } else {
                512usize
            }
        } else {
            444usize
        }
    } else {
        576usize
    };
    let mut base_xr = *xr;
    for i in lp_line..576 {
        base_xr[i] = 0.0;
    }

    // Bitrate-adaptive 0<->1 deadzone + configurable fluctuation (Long blocks only).
    let mut dz_buf = [0.5946f64; 576];
    let deadzone: Option<&[f64; 576]> = if preserve_detail && block_type == 0 {
        let (base_dz, amp) = if bitrate_kbps <= 128 {
            if allow_adaptive_bandwidth && lp_line == 444 {
                (0.54, 0.030)
            } else if allow_adaptive_bandwidth && lp_line == 480 {
                (0.51, 0.038)
            } else {
                (0.48, 0.045)
            }
        } else if bitrate_kbps <= 192 {
            (0.56, 0.025)
        } else {
            (0.585, 0.015)
        };
        match fluctuation_mode {
            Mp3FluctuationMode::Fixed => {
                dz_buf = [base_dz; 576];
            }
            Mp3FluctuationMode::White => {
                let seed = ((gran_idx as u64) << 12) ^ ((ch as u64) << 4) ^ (bitrate_kbps as u64) ^ 0xA5A5;
                let t_white = white_noise_matched(seed, 0xFFFF);
                for i in 0..576 {
                    let s_val = white_noise_matched(seed, i as u64);
                    let hf_taper = 1.0 / (1.0 + (i as f64) / 256.0);
                    let delta = amp * (0.45 * t_white + 0.55 * s_val * hf_taper);
                    dz_buf[i] = (base_dz + delta).clamp(0.42, 0.62);
                }
            }
            Mp3FluctuationMode::TernaryPinkIndep => {
                let seed = ((gran_idx as u64) << 8) ^ ((ch as u64) << 4) ^ (bitrate_kbps as u64);
                let mut spec_pink = TernaryPinkOsc::new(seed);
                for i in 0..576 {
                    let s_val = spec_pink.next_f64();
                    let hf_taper = 1.0 / (1.0 + (i as f64) / 256.0);
                    let delta = amp * (0.45 * temporal_indep + 0.55 * s_val * hf_taper);
                    dz_buf[i] = (base_dz + delta).clamp(0.42, 0.62);
                }
            }
            Mp3FluctuationMode::TernaryPinkLinked => {
                let seed_c = ((gran_idx as u64) << 8) ^ 0xCCu64 ^ (bitrate_kbps as u64);
                let seed_i = ((gran_idx as u64) << 8) ^ ((ch as u64) << 4) ^ (bitrate_kbps as u64);
                let mut spec_c = TernaryPinkOsc::new(seed_c);
                let mut spec_i = TernaryPinkOsc::new(seed_i);
                for i in 0..576 {
                    let sc = spec_c.next_f64();
                    let si = spec_i.next_f64();
                    let c = if let Some(cw) = center_w {
                        cw[i]
                    } else if is_side_channel {
                        0.0
                    } else {
                        1.0
                    };
                    let t_eff = c * temporal_center + (1.0 - c) * temporal_indep;
                    let s_eff = c * sc + (1.0 - c) * si;
                    let hf_taper = 1.0 / (1.0 + (i as f64) / 256.0);
                    let delta = amp * (0.45 * t_eff + 0.55 * s_eff * hf_taper);
                    dz_buf[i] = (base_dz + delta).clamp(0.42, 0.62);
                }
            }
            Mp3FluctuationMode::TernaryAdaptive => {
                dz_buf = [base_dz; 576];
            }
        }
        Some(&dz_buf)
    } else {
        None
    };

    let mut signs = [false; 576];
    let mut base_abs34 = [0.0f64; 576];
    for i in 0..576 {
        signs[i] = base_xr[i] < 0.0;
        let a = base_xr[i].abs();
        if a > 0.0 {
            base_abs34[i] = a.powf(0.75);
        }
    }

    if block_type == 2 {
        // === SHORT BLOCK CLOSED-LOOP OUTER LOOP ===
        let sfb_s = &SFB_SHORT[sr_idx];
        let mut band_e = [[0.0f64; 3]; 12];
        let mut mask_s = [[1e-14f64; 3]; 12];

        let mut line = 0usize;
        for b in 0..12 {
            let width = sfb_s[b + 1] - sfb_s[b];
            for w in 0..3 {
                let mut e = 0.0f64;
                for _ in 0..width {
                    if line < lp_line {
                        e += base_xr[line] * base_xr[line];
                    }
                    line += 1;
                }
                band_e[b][w] = e;
            }
        }
        for b in 0..12 {
            let width = (sfb_s[b + 1] - sfb_s[b]) as f64;
            for w in 0..3 {
                let up1 = if b > 0 { band_e[b - 1][w] * 0.04 } else { 0.0 };
                let dn1 = if b + 1 < 12 { band_e[b + 1][w] * 0.008 } else { 0.0 };
                // Quiet pre-attack sub-window (w=0) gets tighter mask to suppress pre-echo!
                let self_mask = band_e[b][w] * 0.02; // -17 dB self-masking
                let ath = tables.sfb_ath_short[b] * width;
                let ear_factor = if (4..=9).contains(&b) { 0.65 } else { 1.0 };
                mask_s[b][w] = ath.max((self_mask + up1 + dn1) * ear_factor);
            }
        }

        // Iteration 0: baseline sf = 0
        let mut best_g = match run_inner_loop(
            &base_abs34,
            &signs,
            block_type,
            0,
            [0; 21],
            [[0; 3]; 12],
            0,
            target_bits,
            sr_idx,
            deadzone,
            stats,
        ) {
            Some(g) => g,
            None => {
                let mut z = EncodedGranule::default();
                z.global_gain = 255;
                z.block_type = block_type;
                return z;
            }
        };

        if !allow_multibeat_scalefac || target_bits < 600 {
            return best_g;
        }

        let mut nmr = [[0.0f64; 3]; 12];
        let mut best_score =
            eval_distortion_short(&base_xr, &best_g, &mask_s, sr_idx, lp_line, tables, &mut nmr);
        let mut sf_s = [[0u8; 3]; 12];
        let mut cur_nmr = nmr;

        for _iter in 0..MAX_OUTER_ITERS {
            if best_score.over_bands == 0 {
                break;
            }
            let mut changed = false;
            for b in 0..12 {
                for w in 0..3 {
                    let b2 = quantize_beat2_f64(cur_nmr[b][w], 3.0);
                    stats.mb_scalefac.record_val(b2.value());
                    if b2.value() > 0 && sf_s[b][w] < 7 {
                        let inc = if b2.value() >= 3 { 2u8 } else { 1u8 };
                        sf_s[b][w] = (sf_s[b][w] + inc).min(7);
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }

            // Normalize minimum sf to 0 so global_gain absorbs common shift
            let mut min_sf = 7u8;
            for b in 0..12 {
                for w in 0..3 {
                    min_sf = min_sf.min(sf_s[b][w]);
                }
            }
            if min_sf > 0 {
                for b in 0..12 {
                    for w in 0..3 {
                        sf_s[b][w] -= min_sf;
                    }
                }
            }

            let mut max_lo = 0u8;
            let mut max_hi = 0u8;
            for b in 0..6 {
                for w in 0..3 {
                    max_lo = max_lo.max(sf_s[b][w]);
                }
            }
            for b in 6..12 {
                for w in 0..3 {
                    max_hi = max_hi.max(sf_s[b][w]);
                }
            }
            let (sfc, p2_bits) = pick_scalefac_compress(max_lo, max_hi, true);
            if p2_bits == 0 || p2_bits * 5 >= target_bits {
                break;
            }

            // Apply 2^(+0.375 * sf) directly to base_abs34 (since (|x| * 2^(0.5*sf))^0.75 = |x|^0.75 * 2^(0.375*sf))
            let mut scaled_abs34 = base_abs34;
            let mut idx = 0usize;
            for b in 0..12 {
                let width = sfb_s[b + 1] - sfb_s[b];
                for w in 0..3 {
                    let sf = sf_s[b][w];
                    if sf > 0 {
                        let mul = 2.0f64.powf(0.375 * (sf as f64));
                        for _ in 0..width {
                            scaled_abs34[idx] *= mul;
                            idx += 1;
                        }
                    } else {
                        idx += width;
                    }
                }
            }

            if let Some(cand) = run_inner_loop(
                &scaled_abs34,
                &signs,
                block_type,
                sfc,
                [0; 21],
                sf_s,
                p2_bits,
                target_bits,
                sr_idx,
                deadzone,
                stats,
            ) {
                let score =
                    eval_distortion_short(&base_xr, &cand, &mask_s, sr_idx, lp_line, tables, &mut cur_nmr);
                if score.is_better_than(&best_score) {
                    best_score = score;
                    best_g = cand;
                }
            } else {
                break;
            }
        }

        if best_g.scalefac_compress > 0 {
            stats.scalefac_granules += 1;
        }
        return best_g;
    }

    // === LONG / START / STOP BLOCK: TONALITY + MASKING + CLOSED-LOOP OUTER LOOP ===
    let sfb = &SFB_LONG[sr_idx];
    let mut band_e = [0.0f64; 22];
    let mut band_mean_e = [0.0f64; 22];
    let mut tonality = [0.5f64; 21];

    for b in 0..22 {
        let lo = sfb[b];
        let hi = sfb[b + 1];
        let mut e = 0.0f64;
        for i in lo..hi {
            e += base_xr[i] * base_xr[i];
        }
        band_e[b] = e;
        band_mean_e[b] = e / ((hi - lo).max(1) as f64);
        if b < 21 && e > 1e-14 {
            tonality[b] = band_tonality(&base_xr[lo..hi]);
        }
    }

    // N6 consensus high-frequency masking gate (safe Hold preserves band)
    let mut band_mask_trit = [Trit::Hold; 22];
    for b in 0..22 {
        let e = band_mean_e[b];
        let ath = tables.sfb_ath_long[b];
        let neighbor_mask = if b > 0 { band_mean_e[b - 1] * 0.015 } else { 0.0 };
        let t_ath = quantize_trit_f64((e + 1e-15).log10() - (ath + 1e-15).log10(), 0.35);
        let t_nbr =
            quantize_trit_f64((e + 1e-15).log10() - (neighbor_mask + 1e-15).log10(), 0.35);
        let dec = n6_consensus(t_ath, t_nbr);
        stats.n6_psycho.record(dec);
        band_mask_trit[b] = dec;
    }
    if !preserve_detail {
        for b in 16..22 {
            if band_mask_trit[b] == Trit::Neg {
                let lo = sfb[b];
                let hi = sfb[b + 1];
                for i in lo..hi {
                    base_xr[i] = 0.0;
                    base_abs34[i] = 0.0;
                }
            }
        }
    }

    // Compute tonality-weighted simultaneous masking threshold per SFB (0..21)
    let mut mask_l = [1e-14f64; 21];
    for b in 0..21 {
        let width = (sfb[b + 1] - sfb[b]) as f64;
        let up1 = if b > 0 { band_e[b - 1] * 0.035 } else { 0.0 };
        let up2 = if b > 1 { band_e[b - 2] * 0.002 } else { 0.0 };
        let dn1 = if b + 1 < 22 { band_e[b + 1] * 0.006 } else { 0.0 };
        // Tonal band (tonality->1): -22 dB masking (strict); Noise band (tonality->0): -11 dB (relaxed)
        let self_db = -11.0 - 11.0 * tonality[b];
        let self_mask = band_e[b] * 10.0f64.powf(self_db / 10.0);
        // Human ear presence weighting: 2-5 kHz (sfb 7..14) tighter; >9.5 kHz looser at 128k
        let ear_factor = if (7..=14).contains(&b) {
            0.55
        } else if b >= 17 && bitrate_kbps <= 128 {
            2.2
        } else {
            1.0
        };
        let ath = tables.sfb_ath_long[b] * width;
        mask_l[b] = ath.max((self_mask + up1 + up2 + dn1) * ear_factor);
    }

    // Iteration 0: baseline sf = 0
    let mut best_g = match run_inner_loop(
        &base_abs34,
        &signs,
        block_type,
        0,
        [0; 21],
        [[0; 3]; 12],
        0,
        target_bits,
        sr_idx,
        deadzone,
        stats,
    ) {
        Some(g) => g,
        None => {
            let mut z = EncodedGranule::default();
            z.global_gain = 255;
            z.block_type = block_type;
            return z;
        }
    };

    if !allow_multibeat_scalefac || target_bits < 420 {
        return best_g;
    }

    let mut nmr = [0.0f64; 21];
    let mut best_score =
        eval_distortion_long(&base_xr, &best_g, &mask_l, sr_idx, lp_line, tables, &mut nmr);
    let mut sf_l = [0u8; 21];
    let mut cur_nmr = nmr;

    for _iter in 0..MAX_OUTER_ITERS {
        if best_score.over_bands == 0 {
            break;
        }
        let mut changed = false;
        for b in 0..21 {
            if sfb[b] >= lp_line {
                continue;
            }
            let b2 = quantize_beat2_f64(cur_nmr[b], 3.0);
            stats.mb_scalefac.record_val(b2.value());
            if b2.value() > 0 && sf_l[b] < 7 {
                let inc = if b2.value() >= 3 { 2u8 } else { 1u8 };
                sf_l[b] = (sf_l[b] + inc).min(7);
                changed = true;
            }
        }
        if !changed {
            break;
        }

        // Normalize min sf to 0 across bands
        let mut min_sf = 7u8;
        for &v in &sf_l {
            min_sf = min_sf.min(v);
        }
        if min_sf > 0 {
            for v in &mut sf_l {
                *v -= min_sf;
            }
        }

        let max_lo = sf_l[0..11].iter().copied().max().unwrap_or(0);
        let max_hi = sf_l[11..21].iter().copied().max().unwrap_or(0);
        let (sfc, p2_bits) = pick_scalefac_compress(max_lo, max_hi, false);
        if p2_bits == 0 || p2_bits * 6 >= target_bits {
            break;
        }

        let mut scaled_abs34 = base_abs34;
        for b in 0..21 {
            let sf = sf_l[b];
            if sf > 0 {
                let mul = 2.0f64.powf(0.375 * (sf as f64));
                let lo = sfb[b];
                let hi = sfb[b + 1].min(lp_line);
                for i in lo..hi {
                    scaled_abs34[i] *= mul;
                }
            }
        }

        if let Some(cand) = run_inner_loop(
            &scaled_abs34,
            &signs,
            block_type,
            sfc,
            sf_l,
            [[0; 3]; 12],
            p2_bits,
            target_bits,
            sr_idx,
            deadzone,
            stats,
        ) {
            let score =
                eval_distortion_long(&base_xr, &cand, &mask_l, sr_idx, lp_line, tables, &mut cur_nmr);
            if score.is_better_than(&best_score) {
                best_score = score;
                best_g = cand;
            }
        } else {
            break;
        }
    }

    // Closed-loop ternary deadzone feedback (Long blocks only):
    // Dequantize & measure Center vs Side micro-detail energy ratio + actual MSE against `base_xr`,
    // then step deadzone (-1 insufficient / 0 ok / +1 excessive) monotonically and also test fixed 0.5946.
    if preserve_detail && allow_deadzone_feedback && block_type == 0 {
        let mut cur_dz = dz_buf;
        let mut best_fb_mse = eval_granule_mse_and_trits(
            &base_xr,
            &best_g,
            center_w,
            is_side_channel,
            sr_idx,
            lp_line,
            tables,
        );
        // Reconstruct scaled_abs34 for best_g's winning scalefactors
        let mut win_abs34 = base_abs34;
        let mut win_p2 = 0usize;
        if best_g.scalefac_compress > 0 {
            let max_lo = best_g.scalefac_l[0..11].iter().copied().max().unwrap_or(0);
            let max_hi = best_g.scalefac_l[11..21].iter().copied().max().unwrap_or(0);
            let (_sfc, p2b) = pick_scalefac_compress(max_lo, max_hi, false);
            win_p2 = p2b;
            for b in 0..21 {
                let sv = best_g.scalefac_l[b];
                if sv > 0 {
                    let mul = 2.0f64.powf(0.375 * (sv as f64));
                    let lo = sfb[b];
                    let hi = sfb[b + 1].min(lp_line);
                    for i in lo..hi {
                        win_abs34[i] *= mul;
                    }
                }
            }
        }

        // Up to 2 closed-loop ternary feedback steps (Center and Side adjusted independently)
        for _step in 0..2 {
            let c_trit = best_fb_mse.1;
            let s_trit = best_fb_mse.2;
            stats.n6_deadzone_fb.record(c_trit);
            if c_trit == Trit::Hold && s_trit == Trit::Hold {
                break;
            }
            let c_delta = match c_trit {
                Trit::Neg => -0.05,
                Trit::Hold => 0.0,
                Trit::Pos => 0.075,
            };
            let s_delta = match s_trit {
                Trit::Neg => -0.05,
                Trit::Hold => 0.0,
                Trit::Pos => 0.075,
            };
            let mut next_dz = cur_dz;
            for i in 0..576 {
                let is_center = if let Some(cw) = center_w {
                    cw[i] >= 0.5
                } else {
                    !is_side_channel
                };
                let d = if is_center { c_delta } else { s_delta };
                next_dz[i] = (cur_dz[i] + d).clamp(0.42, 0.62);
            }
            if let Some(cand) = run_inner_loop(
                &win_abs34,
                &signs,
                block_type,
                best_g.scalefac_compress,
                best_g.scalefac_l,
                [[0; 3]; 12],
                win_p2,
                target_bits,
                sr_idx,
                Some(&next_dz),
                stats,
            ) {
                let cand_eval = eval_granule_mse_and_trits(
                    &base_xr,
                    &cand,
                    center_w,
                    is_side_channel,
                    sr_idx,
                    lp_line,
                    tables,
                );
                if cand_eval.0 < best_fb_mse.0 {
                    best_fb_mse = cand_eval;
                    best_g = cand;
                    cur_dz = next_dz;
                } else {
                    break;
                }
            } else {
                break;
            }
        }

        // Always test the fixed standard 0.5946 candidate and adopt monotonically if it yields lower distortion
        if let Some(cand_std) = run_inner_loop(
            &win_abs34,
            &signs,
            block_type,
            best_g.scalefac_compress,
            best_g.scalefac_l,
            [[0; 3]; 12],
            win_p2,
            target_bits,
            sr_idx,
            None,
            stats,
        ) {
            let std_eval = eval_granule_mse_and_trits(
                &base_xr,
                &cand_std,
                center_w,
                is_side_channel,
                sr_idx,
                lp_line,
                tables,
            );
            if std_eval.0 < best_fb_mse.0 {
                best_g = cand_std;
            }
        }
    }

    if best_g.scalefac_compress > 0 {
        stats.scalefac_granules += 1;
    }
    best_g
}

/// Evaluate dequantized distortion (weighted MSE) and ternary micro-detail feedback trits
/// independently for Center (`c >= 0.5`) and Side (`c < 0.5`) upper-band components.
/// Returns `(objective_mse, center_trit, side_trit)` where:
/// - `Neg (-1)`: micro-detail insufficient (`ratio < 0.94`) -> lower deadzone
/// - `Hold (0)`: within target tolerance (`0.94..=1.04`) -> keep deadzone
/// - `Pos (+1)`: micro-detail excessive / quantization over-boost (`ratio > 1.04`) -> raise deadzone
fn eval_granule_mse_and_trits(
    base_xr: &[f64; 576],
    g: &EncodedGranule,
    center_w: Option<&[f64; 576]>,
    is_side_channel: bool,
    sr_idx: usize,
    lp_line: usize,
    tables: &EncoderTables,
) -> (f64, Trit, Trit) {
    let sfb = &SFB_LONG[sr_idx];
    let gg = g.global_gain as f64;

    let mut total_mse = 0.0f64;
    let mut micro_mse = 0.0f64;
    let mut c_ref_e = 0.0f64;
    let mut c_dec_e = 0.0f64;
    let mut s_ref_e = 0.0f64;
    let mut s_dec_e = 0.0f64;

    for b in 0..22 {
        let lo = if b < 21 { sfb[b] } else { sfb[21] };
        let hi = if b < 21 { sfb[b + 1].min(lp_line) } else { lp_line };
        if lo >= hi {
            continue;
        }
        let sf = if b < 21 { g.scalefac_l[b] as f64 } else { 0.0 };
        let step = 2.0f64.powf(0.25 * (gg - 210.0 - 2.0 * sf));
        for i in lo..hi {
            let orig = base_xr[i];
            let q = g.is_vals[i];
            let q_abs = q.unsigned_abs() as usize;
            let mag = if q_abs < tables.pow43.len() {
                tables.pow43[q_abs]
            } else {
                (q_abs as f64).powf(4.0 / 3.0)
            };
            let dec = if q < 0 { -mag * step } else { mag * step };
            let err = orig - dec;
            let e2 = err * err;
            total_mse += e2;
            if i >= 128 {
                micro_mse += e2;
                let is_center = if let Some(cw) = center_w {
                    cw[i] >= 0.5
                } else {
                    !is_side_channel
                };
                if is_center {
                    c_ref_e += orig * orig;
                    c_dec_e += dec * dec;
                } else {
                    s_ref_e += orig * orig;
                    s_dec_e += dec * dec;
                }
            }
        }
    }

    let c_trit = if c_ref_e > 1e-12 {
        let ratio = (c_dec_e / c_ref_e).sqrt();
        if ratio > 1.04 {
            Trit::Pos
        } else if ratio < 0.94 {
            Trit::Neg
        } else {
            Trit::Hold
        }
    } else {
        Trit::Hold
    };
    let s_trit = if s_ref_e > 1e-12 {
        let ratio = (s_dec_e / s_ref_e).sqrt();
        if ratio > 1.04 {
            Trit::Pos
        } else if ratio < 0.94 {
            Trit::Neg
        } else {
            Trit::Hold
        }
    } else {
        Trit::Hold
    };

    // Objective combines full-granule MSE + emphasized upper micro-detail MSE
    let obj = total_mse + 4.0 * micro_mse;
    (obj, c_trit, s_trit)
}


/// Build bitrate-adaptive 0 <-> 1 deadzone array for a Long-block granule-channel.
#[allow(clippy::too_many_arguments)]
fn build_long_deadzone(
    bitrate_kbps: u32,
    fluctuation_mode: Mp3FluctuationMode,
    gran_idx: usize,
    ch: usize,
    is_side_channel: bool,
    temporal_center: f64,
    temporal_indep: f64,
    center_w: Option<&[f64; 576]>,
) -> [f64; 576] {
    let mut dz_buf = [0.5946f64; 576];
    let (base_dz, amp) = if bitrate_kbps <= 128 {
        (0.48, 0.045)
    } else if bitrate_kbps <= 192 {
        (0.56, 0.025)
    } else {
        (0.585, 0.015)
    };
    match fluctuation_mode {
        Mp3FluctuationMode::Fixed => {
            dz_buf = [base_dz; 576];
        }
        Mp3FluctuationMode::White => {
            let seed = ((gran_idx as u64) << 12) ^ ((ch as u64) << 4) ^ (bitrate_kbps as u64) ^ 0xA5A5;
            let t_white = white_noise_matched(seed, 0xFFFF);
            for i in 0..576 {
                let s_val = white_noise_matched(seed, i as u64);
                let hf_taper = 1.0 / (1.0 + (i as f64) / 256.0);
                let delta = amp * (0.45 * t_white + 0.55 * s_val * hf_taper);
                dz_buf[i] = (base_dz + delta).clamp(0.42, 0.62);
            }
        }
        Mp3FluctuationMode::TernaryPinkIndep => {
            let seed = ((gran_idx as u64) << 8) ^ ((ch as u64) << 4) ^ (bitrate_kbps as u64);
            let mut spec_pink = TernaryPinkOsc::new(seed);
            for i in 0..576 {
                let s_val = spec_pink.next_f64();
                let hf_taper = 1.0 / (1.0 + (i as f64) / 256.0);
                let delta = amp * (0.45 * temporal_indep + 0.55 * s_val * hf_taper);
                dz_buf[i] = (base_dz + delta).clamp(0.42, 0.62);
            }
        }
        Mp3FluctuationMode::TernaryPinkLinked => {
            let seed_c = ((gran_idx as u64) << 8) ^ 0xCCu64 ^ (bitrate_kbps as u64);
            let seed_i = ((gran_idx as u64) << 8) ^ ((ch as u64) << 4) ^ (bitrate_kbps as u64);
            let mut spec_c = TernaryPinkOsc::new(seed_c);
            let mut spec_i = TernaryPinkOsc::new(seed_i);
            for i in 0..576 {
                let sc = spec_c.next_f64();
                let si = spec_i.next_f64();
                let c = if let Some(cw) = center_w {
                    cw[i]
                } else if is_side_channel {
                    0.0
                } else {
                    1.0
                };
                let t_eff = c * temporal_center + (1.0 - c) * temporal_indep;
                let s_eff = c * sc + (1.0 - c) * si;
                let hf_taper = 1.0 / (1.0 + (i as f64) / 256.0);
                let delta = amp * (0.45 * t_eff + 0.55 * s_eff * hf_taper);
                dz_buf[i] = (base_dz + delta).clamp(0.42, 0.62);
            }
        }
        Mp3FluctuationMode::TernaryAdaptive => {
            dz_buf = [base_dz; 576];
        }
    }
    dz_buf
}

/// N6 ternary L/R global_gain & center-band scalefactor coupling on LR Long stereo granules.
/// - `-1` (Neg): keep L and R fully independent
/// - `0`  (Hold): softly constrain `|global_gain_L - global_gain_R| <= 2`
/// - `+1` (Pos): actively unify `global_gain` (0 diff) and synchronize center-coherent band scalefactors
#[allow(clippy::too_many_arguments)]
fn couple_stereo_granule_lr(
    xr_l: &[f64; 576],
    xr_r: &[f64; 576],
    g0: &EncodedGranule,
    g1: &EncodedGranule,
    center_w: &[f64; 576],
    sr_idx: usize,
    bitrate_kbps: u32,
    gr_budget: usize,
    preserve_detail: bool,
    allow_adaptive_bandwidth: bool,
    fluctuation_mode: Mp3FluctuationMode,
    gran_idx: usize,
    t_center: f64,
    t_indep: [f64; 2],
    stats: &mut Mp3EncodeStats,
) -> Option<(EncodedGranule, EncodedGranule)> {
    let lp_line = if bitrate_kbps <= 128 {
        if preserve_detail {
            if allow_adaptive_bandwidth {
                select_adaptive_lp_line_stereo(xr_l, xr_r)
            } else {
                512usize
            }
        } else {
            444usize
        }
    } else {
        576usize
    };
    let sfb = &SFB_LONG[sr_idx];

    // Measure energy-weighted center coherence (both full-band and upper detail band 128..lp_line)
    let mut full_num = 0.0f64;
    let mut full_den = 0.0f64;
    let mut hf_num = 0.0f64;
    let mut hf_den = 0.0f64;
    for i in 0..lp_line {
        let e = xr_l[i] * xr_l[i] + xr_r[i] * xr_r[i];
        full_num += e * center_w[i];
        full_den += e;
        if i >= 128 {
            hf_num += e * center_w[i];
            hf_den += e;
        }
    }
    if full_den < 1e-16 {
        return None;
    }
    let full_c = full_num / full_den;
    let hf_c = if hf_den > 1e-14 { hf_num / hf_den } else { 0.0 };
    let center_score = full_c.max(hf_c);

    // Compute per-band center coherence & effective quantization step mismatch
    let mut band_c = [0.0f64; 21];
    let mut max_center_eff_diff = 0i32;
    let gg0 = g0.global_gain as i32;
    let gg1 = g1.global_gain as i32;
    for b in 0..21 {
        let lo = sfb[b];
        let hi = sfb[b + 1].min(lp_line);
        let mut bn = 0.0f64;
        let mut bd = 0.0f64;
        for i in lo..hi {
            let e = xr_l[i] * xr_l[i] + xr_r[i] * xr_r[i];
            bn += e * center_w[i];
            bd += e;
        }
        if bd > 1e-16 {
            band_c[b] = bn / bd;
            if band_c[b] >= 0.65 {
                let eff0 = gg0 - 2 * (g0.scalefac_l[b] as i32);
                let eff1 = gg1 - 2 * (g1.scalefac_l[b] as i32);
                max_center_eff_diff = max_center_eff_diff.max((eff0 - eff1).abs());
            }
        }
    }

    let gap = (gg0 - gg1).abs();
    let c_trit = if center_score >= 0.55 {
        Trit::Pos
    } else if center_score >= 0.25 {
        Trit::Hold
    } else {
        Trit::Neg
    };
    let g_trit = if gap >= 2 || max_center_eff_diff >= 2 {
        Trit::Pos
    } else if gap == 1 || max_center_eff_diff == 1 {
        Trit::Hold
    } else {
        Trit::Neg
    };
    let decision = n6_consensus(c_trit, g_trit);
    stats.n6_gain_coupling.record(decision);

    // -1 (Neg): keep independent; 0 (Hold): only couple if gap > 2; +1 (Pos): unify gain + center sf
    if decision == Trit::Neg {
        return None;
    }
    if decision == Trit::Hold && gap <= 2 {
        return None;
    }
    if decision == Trit::Pos && gap == 0 && max_center_eff_diff == 0 {
        return None;
    }

    // Prepare abs34, signs, and deadzone for L and R
    let xrs = [xr_l, xr_r];
    let mut signs = [[false; 576]; 2];
    let mut abs34 = [[0.0f64; 576]; 2];
    for ch in 0..2 {
        for i in 0..lp_line {
            let v = xrs[ch][i];
            signs[ch][i] = v < 0.0;
            let a = v.abs();
            if a > 0.0 {
                abs34[ch][i] = a.powf(0.75);
            }
        }
    }

    let mut sf = [g0.scalefac_l, g1.scalefac_l];
    let mut sfc = [g0.scalefac_compress, g1.scalefac_compress];
    let mut p2 = [0usize; 2];

    if decision == Trit::Pos {
        // Synchronize scalefactors on center-coherent bands so L and R share the exact same step size!
        for b in 0..21 {
            if band_c[b] >= 0.65 {
                let shared = sf[0][b].max(sf[1][b]);
                sf[0][b] = shared;
                sf[1][b] = shared;
            }
        }
    }

    for ch in 0..2 {
        let max_lo = sf[ch][0..11].iter().copied().max().unwrap_or(0);
        let max_hi = sf[ch][11..21].iter().copied().max().unwrap_or(0);
        if max_lo == 0 && max_hi == 0 {
            sfc[ch] = 0;
            p2[ch] = 0;
        } else {
            let (c_idx, bits) = pick_scalefac_compress(max_lo, max_hi, false);
            sfc[ch] = c_idx;
            p2[ch] = bits;
        }
        for b in 0..21 {
            let sv = sf[ch][b];
            if sv > 0 {
                let mul = 2.0f64.powf(0.375 * (sv as f64));
                let lo = sfb[b];
                let hi = sfb[b + 1].min(lp_line);
                for i in lo..hi {
                    abs34[ch][i] *= mul;
                }
            }
        }
    }

    let dz0 = if preserve_detail {
        Some(build_long_deadzone(bitrate_kbps, fluctuation_mode, gran_idx, 0, false, t_center, t_indep[0], Some(center_w)))
    } else {
        None
    };
    let dz1 = if preserve_detail {
        Some(build_long_deadzone(bitrate_kbps, fluctuation_mode, gran_idx, 1, false, t_center, t_indep[1], Some(center_w)))
    } else {
        None
    };

    // Compute minimum valid global_gain (no quantized value > 8190) across both channels
    let mut min_gg = 0i32;
    for ch in 0..2 {
        let max_a34 = abs34[ch].iter().fold(0.0f64, |m, &v| m.max(v));
        if max_a34 > 1e-12 {
            let mg = (210.0 + (16.0 / 3.0) * (max_a34 / 8190.0).max(1e-12).log2()).ceil() as i32;
            min_gg = min_gg.max(mg);
        }
    }

    let max_gap = if decision == Trit::Pos { 0i32 } else { 2i32 };
    let l_is_finer = gg0 <= gg1;

    // Binary search the finest base global_gain such that both channels fit inside gr_budget
    // with `|gg_L - gg_R| <= max_gap`.
    let mut lo = min_gg.max(gg0.min(gg1).saturating_sub(2)).clamp(0, 255);
    let mut hi = 255i32;
    let mut best: Option<(EncodedGranule, EncodedGranule)> = None;

    while lo <= hi {
        let mid = (lo + hi) / 2;
        let (try_gg0, try_gg1) = if max_gap == 0 {
            (mid as u8, mid as u8)
        } else if l_is_finer {
            (mid as u8, (mid + max_gap).min(255) as u8)
        } else {
            ((mid + max_gap).min(255) as u8, mid as u8)
        };
        let c0 = try_quantize_and_pack(
            &abs34[0],
            &signs[0],
            try_gg0,
            0,
            sfc[0],
            sf[0],
            [[0; 3]; 12],
            p2[0],
            sr_idx,
            dz0.as_ref(),
            stats,
        );
        let c1 = try_quantize_and_pack(
            &abs34[1],
            &signs[1],
            try_gg1,
            0,
            sfc[1],
            sf[1],
            [[0; 3]; 12],
            p2[1],
            sr_idx,
            dz1.as_ref(),
            stats,
        );
        if c0.part2_3_length <= 4095
            && c1.part2_3_length <= 4095
            && c0.part2_3_length + c1.part2_3_length <= gr_budget
        {
            best = Some((c0, c1));
            hi = mid - 1;
        } else {
            lo = mid + 1;
        }
    }
    best
}

/// Quantize `abs34` at `global_gain`, split into big_values/count1/rzero, and pick optimal Huffman tables.
#[allow(clippy::too_many_arguments)]
fn try_quantize_and_pack(
    abs34: &[f64; 576],
    signs: &[bool; 576],
    global_gain: u8,
    block_type: u8,
    scalefac_compress: u8,
    scalefac_l: [u8; 21],
    scalefac_s: [[u8; 3]; 12],
    part2_bits: usize,
    sr_idx: usize,
    deadzone: Option<&[f64; 576]>,
    stats: &mut Mp3EncodeStats,
) -> EncodedGranule {
    let inv_step_34 = 2.0f64.powf(-0.1875 * ((global_gain as f64) - 210.0));
    let mut is_vals = [0i32; 576];

    for i in 0..576 {
        let a = abs34[i];
        if a > 0.0 {
            let scaled = a * inv_step_34;
            // In preserve_detail mode (Long blocks only), use bitrate-adaptive 0 <-> 1 deadzone
            // with optional multi-beat ternary 1/f fluctuation to avoid harsh zero-dropout stepping.
            let q = if let Some(dz) = deadzone {
                if scaled < 1.5946 {
                    if scaled >= dz[i] { 1 } else { 0 }
                } else {
                    (scaled + 0.4054).floor() as i32
                }
            } else {
                (scaled + 0.4054).floor() as i32
            };
            if q > 0 {
                let qc = q.min(8191);
                is_vals[i] = if signs[i] { -qc } else { qc };
            }
        }
    }

    let mut nz_end = 576usize;
    while nz_end >= 2 && is_vals[nz_end - 1] == 0 && is_vals[nz_end - 2] == 0 {
        nz_end -= 2;
    }

    let mut big_end = nz_end;
    while big_end >= 4 {
        let q = &is_vals[big_end - 4..big_end];
        if q.iter().all(|&v| v.abs() <= 1) {
            big_end -= 4;
        } else {
            break;
        }
    }
    let count1_end = nz_end;
    let big_values = big_end / 2;

    let c1_a = measure_count1_bits(0, &is_vals[big_end..count1_end]);
    let c1_b = measure_count1_bits(1, &is_vals[big_end..count1_end]);
    let c1_cmp = compare_cost_trit(c1_b as i64, c1_a as i64, 2);
    stats.n6_bitalloc.record(c1_cmp);
    let (count1table_select, count1_bits) = if c1_cmp == Trit::Pos {
        (1u8, c1_b)
    } else {
        (0u8, c1_a)
    };

    let mut best_r0_cnt = 0u8;
    let mut best_r1_cnt = 0u8;
    let mut best_r0_end = 0usize;
    let mut best_r1_end = 0usize;
    let mut best_tbls = [0usize; 3];
    let mut best_bits = usize::MAX;

    if block_type != 0 {
        let r0_end = 36usize.min(big_end);
        let r1_end = big_end;
        let (t0, b0) = select_best_table(&is_vals[0..r0_end]);
        let (t1, b1) = select_best_table(&is_vals[r0_end..r1_end]);
        best_r0_end = r0_end;
        best_r1_end = r1_end;
        best_tbls = [t0, t1, 0];
        best_bits = b0 + b1;
    } else {
        let sfb = &SFB_LONG[sr_idx];
        let mut active_sfb = 1usize;
        for b in 1..=21 {
            if sfb[b] <= big_end {
                active_sfb = b;
            }
        }
        let r0_candidates: [u8; 6] = [
            ((active_sfb / 3).clamp(1, 15)) as u8,
            ((active_sfb / 2).clamp(1, 15)) as u8,
            ((active_sfb * 2 / 3).clamp(1, 15)) as u8,
            4,
            7,
            10,
        ];
        let r1_candidates: [u8; 4] = [
            ((active_sfb / 4).clamp(1, 7)) as u8,
            ((active_sfb / 3).clamp(1, 7)) as u8,
            3,
            5,
        ];

        for &r0c in &r0_candidates {
            let r0_idx = ((r0c as usize) + 1).min(22);
            let r0_end = sfb[r0_idx].min(big_end);
            let (t0, b0) = select_best_table(&is_vals[0..r0_end]);
            for &r1c in &r1_candidates {
                let r1_idx = (r0_idx + (r1c as usize) + 1).min(22);
                let r1_end = sfb[r1_idx].min(big_end).max(r0_end);
                let (t1, b1) = select_best_table(&is_vals[r0_end..r1_end]);
                let (t2, b2) = select_best_table(&is_vals[r1_end..big_end]);
                let total_bv = b0 + b1 + b2;
                if total_bv < best_bits {
                    best_bits = total_bv;
                    best_r0_cnt = r0c;
                    best_r1_cnt = r1c;
                    best_r0_end = r0_end;
                    best_r1_end = r1_end;
                    best_tbls = [t0, t1, t2];
                }
            }
        }

        if best_bits == usize::MAX {
            let r0c = 7u8;
            let r1c = 5u8;
            let r0_end = sfb[8].min(big_end);
            let r1_end = sfb[14].min(big_end).max(r0_end);
            let (t0, b0) = select_best_table(&is_vals[0..r0_end]);
            let (t1, b1) = select_best_table(&is_vals[r0_end..r1_end]);
            let (t2, b2) = select_best_table(&is_vals[r1_end..big_end]);
            best_r0_cnt = r0c;
            best_r1_cnt = r1c;
            best_r0_end = r0_end;
            best_r1_end = r1_end;
            best_tbls = [t0, t1, t2];
            best_bits = b0 + b1 + b2;
        }
    }

    EncodedGranule {
        part2_3_length: part2_bits + best_bits + count1_bits,
        big_values,
        global_gain,
        scalefac_compress,
        scalefac_l,
        scalefac_s,
        block_type,
        region0_count: best_r0_cnt,
        region1_count: best_r1_cnt,
        table_select: best_tbls,
        preflag: false,
        count1table_select,
        r0_end: best_r0_end,
        r1_end: best_r1_end,
        count1_end,
        is_vals,
    }
}

/// Pack MPEG-1 Layer III frame header (4 bytes) + side information (17 or 32 bytes).
#[allow(clippy::too_many_arguments)]
fn pack_frame_header_and_side_info(
    bitrate_idx: u8,
    sr_idx: u8,
    padding: u8,
    nch: usize,
    use_ms: bool,
    main_data_begin: usize,
    encoded: &[[EncodedGranule; 2]; 2],
) -> Vec<u8> {
    let mut bw = BitWriter::with_capacity(4 + 32);

    bw.write_bits(0x7FF, 11);
    bw.write_bits(0b11, 2); // MPEG-1
    bw.write_bits(0b01, 2); // Layer III
    bw.write_bits(1, 1); // no CRC
    bw.write_bits(bitrate_idx as u64, 4);
    bw.write_bits(sr_idx as u64, 2);
    bw.write_bits(padding as u64, 1);
    bw.write_bits(0, 1);
    // Use consistent Joint Stereo channel_mode (0b01) for stereo streams (like LAME),
    // toggling mode_extension 0b10 (MS) vs 0b00 (LR) so demuxers never drop frame 0 on LR<->MS transitions.
    let (mode, mode_ext) = if nch == 1 {
        (0b11u64, 0b00u64)
    } else if use_ms {
        (0b01u64, 0b10u64)
    } else {
        (0b01u64, 0b00u64)
    };
    bw.write_bits(mode, 2);
    bw.write_bits(mode_ext, 2);
    bw.write_bits(0, 1);
    bw.write_bits(1, 1);
    bw.write_bits(0, 2);

    bw.write_bits((main_data_begin.min(MAX_RESERVOIR_BYTES)) as u64, 9);
    if nch == 1 {
        bw.write_bits(0, 5);
        bw.write_bits(0, 4);
    } else {
        bw.write_bits(0, 3);
        bw.write_bits(0, 8);
    }

    for gr in 0..2 {
        for ch in 0..nch {
            let g = &encoded[gr][ch];
            bw.write_bits(g.part2_3_length as u64, 12);
            bw.write_bits(g.big_values as u64, 9);
            bw.write_bits(g.global_gain as u64, 8);
            bw.write_bits(g.scalefac_compress as u64, 4);
            if g.block_type != 0 {
                bw.write_bits(1, 1); // window_switching_flag = 1
                bw.write_bits(g.block_type as u64, 2);
                bw.write_bits(0, 1); // mixed_block_flag = 0
                bw.write_bits(g.table_select[0] as u64, 5);
                bw.write_bits(g.table_select[1] as u64, 5);
                bw.write_bits(0, 9); // subblock_gain[0..3] = 0
            } else {
                bw.write_bits(0, 1); // window_switching_flag = 0
                bw.write_bits(g.table_select[0] as u64, 5);
                bw.write_bits(g.table_select[1] as u64, 5);
                bw.write_bits(g.table_select[2] as u64, 5);
                bw.write_bits(g.region0_count as u64, 4);
                bw.write_bits(g.region1_count as u64, 3);
            }
            bw.write_bits(if g.preflag { 1 } else { 0 }, 1);
            bw.write_bits(0, 1); // scalefac_scale = 0
            bw.write_bits(g.count1table_select as u64, 1);
        }
    }

    bw.into_bytes()
}

/// Pack a frame's main_data (scalefactors for Long/Short + Huffman) into byte-aligned bytes.
fn pack_frame_main_data(
    nch: usize,
    encoded: &[[EncodedGranule; 2]; 2],
) -> Result<Vec<u8>, String> {
    let mut bw = BitWriter::with_capacity(512);
    for gr in 0..2 {
        for ch in 0..nch {
            let g = &encoded[gr][ch];
            let gr_start = bw.total_bits();

            // Part 2: Scalefactors (Long/Start/Stop OR Short)
            if g.scalefac_compress > 0 {
                let s1 = SLEN1_TABLE[g.scalefac_compress as usize] as u32;
                let s2 = SLEN2_TABLE[g.scalefac_compress as usize] as u32;
                if g.block_type == 2 {
                    if s1 > 0 {
                        for sfb in 0..6 {
                            for w in 0..3 {
                                bw.write_bits(g.scalefac_s[sfb][w] as u64, s1);
                            }
                        }
                    }
                    if s2 > 0 {
                        for sfb in 6..12 {
                            for w in 0..3 {
                                bw.write_bits(g.scalefac_s[sfb][w] as u64, s2);
                            }
                        }
                    }
                } else {
                    if s1 > 0 {
                        for sfb in 0..11 {
                            bw.write_bits(g.scalefac_l[sfb] as u64, s1);
                        }
                    }
                    if s2 > 0 {
                        for sfb in 11..21 {
                            bw.write_bits(g.scalefac_l[sfb] as u64, s2);
                        }
                    }
                }
            }

            // Part 3: Huffman big_values + count1
            let big_end = g.big_values * 2;
            encode_big_values(&mut bw, g.table_select[0], &g.is_vals[0..g.r0_end])?;
            encode_big_values(&mut bw, g.table_select[1], &g.is_vals[g.r0_end..g.r1_end])?;
            if g.block_type == 0 {
                encode_big_values(&mut bw, g.table_select[2], &g.is_vals[g.r1_end..big_end])?;
            }
            encode_count1(&mut bw, g.count1table_select, &g.is_vals[big_end..g.count1_end]);

            let gr_written = bw.total_bits() - gr_start;
            if gr_written != g.part2_3_length {
                return Err(format!(
                    "internal MP3 part2_3 bit count mismatch: wrote {} expected {}",
                    gr_written, g.part2_3_length
                ));
            }
        }
    }

    let rem = bw.total_bits() % 8;
    if rem != 0 {
        bw.write_bits(0, (8 - rem) as u32);
    }
    Ok(bw.into_bytes())
}
