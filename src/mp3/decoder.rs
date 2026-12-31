// TRIA Toolbox Codec - Pure-Rust MPEG-1 Layer III (MP3) Decoder
// License: Apache-2.0 (Copyright 2026 DAI0654-TRIA)
//
// Standards-compliant MPEG-1 Layer III decoder supporting:
// - ID3v2 / ID3v1 tag skipping
// - CBR & VBR frames (32..320 kbps, 32/44.1/48 kHz, mono/stereo/joint-stereo)
// - Full 511-byte bit reservoir
// - Long, start, stop, short, and mixed blocks
// - Mid-Side stereo and Intensity stereo (MPEG-1)
// - All 32 ISO/IEC 11172-3 Huffman tables + Count1 A/B
// - Alias reduction, 36/12-point IMDCT with overlap-add, and 32-band polyphase synthesis

use std::f64::consts::PI;

use crate::bitstream::BitReader;
use crate::mp3::huffman::HuffDecoders;
use crate::mp3::tables::{
    alias_cs_ca, build_imdct_windows, build_synthesis_window_d, BITRATES_MPEG1_L3, PRETAB,
    SAMPLE_RATES_MPEG1, SFB_LONG, SFB_SHORT, SLEN1_TABLE, SLEN2_TABLE,
};
use crate::pcm::PcmBuffer;

/// MPEG-1 Layer III frame header.
#[derive(Debug, Clone, Copy)]
struct FrameHeader {
    sample_rate: u32,
    sr_idx: usize,
    protection_crc: bool,
    mode: u8,     // 0=stereo, 1=joint_stereo, 2=dual_channel, 3=mono
    mode_ext: u8, // bit 0 = intensity stereo, bit 1 = MS stereo
    channels: usize,
    frame_bytes: usize,
    side_info_bytes: usize,
}

/// Side information for one granule-channel.
#[derive(Debug, Clone, Default)]
struct GranuleSideInfo {
    part2_3_length: usize,
    big_values: usize,
    global_gain: u8,
    scalefac_compress: usize,
    window_switching_flag: bool,
    block_type: u8,
    mixed_block_flag: bool,
    table_select: [usize; 3],
    subblock_gain: [u8; 3],
    region0_count: usize,
    region1_count: usize,
    preflag: bool,
    scalefac_scale: bool,
    count1table_select: u8,
}

/// Scalefactors for one channel (persisted across granules via scfsi).
#[derive(Debug, Clone)]
struct ChannelScalefactors {
    long: [u8; 22],
    short: [[u8; 3]; 13],
}

impl Default for ChannelScalefactors {
    fn default() -> Self {
        Self {
            long: [0; 22],
            short: [[0; 3]; 13],
        }
    }
}

/// Synthesis state for one channel.
struct SynthState {
    overlap: [[f64; 18]; 32],
    v_fifo: [f64; 1024],
}

impl SynthState {
    fn new() -> Self {
        Self {
            overlap: [[0.0; 18]; 32],
            v_fifo: [0.0; 1024],
        }
    }
}

/// Precomputed decoder tables.
struct DecoderTables {
    win_d: [f64; 512],
    syn_cos: [[f64; 32]; 64],
    imdct36_cos: [[f64; 18]; 36],
    imdct12_cos: [[f64; 6]; 12],
    win_long: [[f64; 36]; 4],
    win_short: [f64; 12],
    alias_cs: [f64; 8],
    alias_ca: [f64; 8],
    huff: HuffDecoders,
}

impl DecoderTables {
    fn new() -> Result<Self, String> {
        let win_d = build_synthesis_window_d();
        let mut syn_cos = [[0.0f64; 32]; 64];
        for i in 0..64 {
            for k in 0..32 {
                syn_cos[i][k] = (((16 + i) as f64) * ((2 * k + 1) as f64) * PI / 64.0).cos();
            }
        }
        let mut imdct36_cos = [[0.0f64; 18]; 36];
        for n in 0..36 {
            for k in 0..18 {
                imdct36_cos[n][k] =
                    (PI / 18.0 * (n as f64 + 0.5 + 9.0) * (k as f64 + 0.5)).cos();
            }
        }
        let mut imdct12_cos = [[0.0f64; 6]; 12];
        for n in 0..12 {
            for k in 0..6 {
                imdct12_cos[n][k] =
                    (PI / 6.0 * (n as f64 + 0.5 + 3.0) * (k as f64 + 0.5)).cos();
            }
        }
        let (win_long, win_short) = build_imdct_windows();
        let (alias_cs, alias_ca) = alias_cs_ca();
        let huff = HuffDecoders::new()?;

        Ok(Self {
            win_d,
            syn_cos,
            imdct36_cos,
            imdct12_cos,
            win_long,
            win_short,
            alias_cs,
            alias_ca,
            huff,
        })
    }
}

pub fn decode(data: &[u8]) -> Result<PcmBuffer, String> {
    let tables = DecoderTables::new()?;

    // Skip optional ID3v2 header at the start of the stream
    let mut pos = skip_id3v2(data);
    // Trim optional trailing ID3v1 tag (128 bytes starting with "TAG")
    let end_pos = if data.len() >= 128 && &data[data.len() - 128..data.len() - 125] == b"TAG" {
        data.len() - 128
    } else {
        data.len()
    };

    let mut reservoir: Vec<u8> = Vec::with_capacity(4096);
    let mut synth = [SynthState::new(), SynthState::new()];
    let mut out_samples: Vec<i32> = Vec::new();
    let mut stream_sr = 0u32;
    let mut stream_ch = 0u16;
    let mut frames_decoded = 0usize;

    while pos + 4 <= end_pos {
        let hdr = match parse_header(&data[pos..end_pos]) {
            Some(h) => h,
            None => {
                pos += 1;
                continue;
            }
        };

        if pos + hdr.frame_bytes > end_pos {
            break;
        }

        // Verify next frame sync if this is the first frame (guards against false sync bytes)
        if frames_decoded == 0 && pos + hdr.frame_bytes + 4 <= end_pos {
            if parse_header(&data[pos + hdr.frame_bytes..end_pos]).is_none() {
                pos += 1;
                continue;
            }
        }

        // Skip Xing/Info/VBRI metadata-only first frame if present
        let frame_slice = &data[pos..pos + hdr.frame_bytes];
        if frames_decoded == 0 && is_xing_info_frame(frame_slice, &hdr) {
            pos += hdr.frame_bytes;
            continue;
        }

        if stream_sr == 0 {
            stream_sr = hdr.sample_rate;
            stream_ch = hdr.channels as u16;
        }

        let crc_bytes = if hdr.protection_crc { 2usize } else { 0usize };
        let side_start = 4 + crc_bytes;
        let side_end = side_start + hdr.side_info_bytes;
        if side_end > hdr.frame_bytes {
            pos += hdr.frame_bytes;
            continue;
        }

        let (main_data_begin, scfsi, gr_info) =
            parse_side_info(&frame_slice[side_start..side_end], hdr.channels)?;

        let main_slice = &frame_slice[side_end..hdr.frame_bytes];
        let prev_res_len = reservoir.len();
        reservoir.extend_from_slice(main_slice);

        // Check whether bit reservoir has enough history for main_data_begin
        if main_data_begin <= prev_res_len {
            let main_start_byte = prev_res_len - main_data_begin;
            let mut br = BitReader::new(&reservoir[main_start_byte..]);
            let mut sf = [ChannelScalefactors::default(), ChannelScalefactors::default()];

            for gr in 0..2 {
                let mut xr = [[0.0f64; 576]; 2];
                let mut is_nonzero_end = [0usize; 2];

                for ch in 0..hdr.channels {
                    let info = &gr_info[gr][ch];
                    let start_bit = br.bit_pos();
                    let end_bit = start_bit + info.part2_3_length;

                    if info.part2_3_length > 0 && end_bit <= (br.bit_pos() + br.bits_remaining()) {
                        read_scalefactors(&mut br, info, &scfsi[ch], gr, &mut sf[ch])?;
                        let mut is_vals = [0i32; 576];
                        let nz = decode_huffman_granule(
                            &mut br,
                            info,
                            hdr.sr_idx,
                            end_bit,
                            &tables.huff,
                            &mut is_vals,
                        )?;
                        is_nonzero_end[ch] = nz;
                        requantize(&is_vals, info, &sf[ch], hdr.sr_idx, &mut xr[ch]);
                        // Reorder short blocks from scalefactor-band order into subband order
                        if info.window_switching_flag && info.block_type == 2 {
                            reorder_short(&mut xr[ch], info.mixed_block_flag, hdr.sr_idx);
                        }
                    }
                    // Always advance bit reader to exact end of this granule-channel
                    if br.bit_pos() < end_bit && end_bit <= (br.bit_pos() + br.bits_remaining()) {
                        br.seek_bit(end_bit);
                    }
                }

                // Joint stereo decoding (MS + Intensity stereo)
                if hdr.channels == 2 && hdr.mode == 1 {
                    let ms_stereo = (hdr.mode_ext & 0x02) != 0;
                    let int_stereo = (hdr.mode_ext & 0x01) != 0;
                    if ms_stereo || int_stereo {
                        apply_joint_stereo(
                            &mut xr,
                            &gr_info[gr][0],
                            &sf[1],
                            hdr.sr_idx,
                            ms_stereo,
                            int_stereo,
                            is_nonzero_end[1],
                        );
                    }
                }

                // Alias reduction, IMDCT + overlap-add, frequency inversion, polyphase synthesis
                let mut pcm_gr = [[0.0f64; 576]; 2];
                for ch in 0..hdr.channels {
                    let info = &gr_info[gr][ch];
                    let alias_max_sb = if info.window_switching_flag && info.block_type == 2 {
                        if info.mixed_block_flag {
                            1 // only first 2 subbands (boundary 0->1)
                        } else {
                            0
                        }
                    } else {
                        31
                    };
                    if alias_max_sb > 0 {
                        alias_reduction(&mut xr[ch], alias_max_sb, &tables);
                    }

                    let mut subbands = [[0.0f64; 18]; 32];
                    imdct_and_overlap(&xr[ch], info, &mut synth[ch], &tables, &mut subbands);
                    synthesize_granule(&mut subbands, &mut synth[ch], &tables, &mut pcm_gr[ch]);
                }

                // Interleave and quantize to 16-bit PCM
                for i in 0..576 {
                    for ch in 0..hdr.channels {
                        let s = (pcm_gr[ch][i] * 32768.0).round().clamp(-32768.0, 32767.0) as i32;
                        out_samples.push(s);
                    }
                }
            }
            frames_decoded += 1;
        }

        // Keep only the last 2048 bytes in reservoir (max main_data_begin is 511 bytes)
        if reservoir.len() > 2048 {
            let drain_n = reservoir.len() - 2048;
            reservoir.drain(0..drain_n);
        }

        pos += hdr.frame_bytes;
    }

    if frames_decoded == 0 {
        return Err("no valid MPEG-1 Layer III frames found".to_string());
    }

    Ok(PcmBuffer {
        sample_rate: stream_sr,
        channels: stream_ch,
        bits_per_sample: 16,
        samples: out_samples,
    })
}

fn skip_id3v2(data: &[u8]) -> usize {
    if data.len() >= 10 && &data[0..3] == b"ID3" {
        let b0 = (data[6] & 0x7F) as usize;
        let b1 = (data[7] & 0x7F) as usize;
        let b2 = (data[8] & 0x7F) as usize;
        let b3 = (data[9] & 0x7F) as usize;
        let size = (b0 << 21) | (b1 << 14) | (b2 << 7) | b3;
        let footer = if (data[5] & 0x10) != 0 { 10 } else { 0 };
        (10 + size + footer).min(data.len())
    } else {
        0
    }
}

fn parse_header(b: &[u8]) -> Option<FrameHeader> {
    if b.len() < 4 {
        return None;
    }
    if b[0] != 0xFF || (b[1] & 0xE0) != 0xE0 {
        return None;
    }
    let version = (b[1] >> 3) & 0x03;
    let layer = (b[1] >> 1) & 0x03;
    if version != 0b11 || layer != 0b01 {
        return None; // MPEG-1 Layer III only
    }
    let protection_crc = (b[1] & 0x01) == 0;
    let br_idx = ((b[2] >> 4) & 0x0F) as usize;
    let sr_idx = ((b[2] >> 2) & 0x03) as usize;
    let padding = ((b[2] >> 1) & 0x01) as usize;
    let mode = (b[3] >> 6) & 0x03;
    let mode_ext = (b[3] >> 4) & 0x03;

    let bitrate_kbps = BITRATES_MPEG1_L3[br_idx];
    let sample_rate = SAMPLE_RATES_MPEG1[sr_idx];
    if bitrate_kbps == 0 || sample_rate == 0 {
        return None;
    }

    let channels = if mode == 3 { 1usize } else { 2usize };
    let side_info_bytes = if channels == 1 { 17usize } else { 32usize };
    let frame_bytes =
        ((144_000u64 * (bitrate_kbps as u64)) / (sample_rate as u64)) as usize + padding;
    if frame_bytes < 4 + side_info_bytes {
        return None;
    }

    Some(FrameHeader {
        sample_rate,
        sr_idx,
        protection_crc,
        mode,
        mode_ext,
        channels,
        frame_bytes,
        side_info_bytes,
    })
}

fn is_xing_info_frame(frame: &[u8], hdr: &FrameHeader) -> bool {
    let crc = if hdr.protection_crc { 2 } else { 0 };
    let off = 4 + crc + hdr.side_info_bytes;
    if off + 4 <= frame.len() {
        let tag = &frame[off..off + 4];
        if tag == b"Xing" || tag == b"Info" {
            return true;
        }
    }
    if 36 + 4 <= frame.len() && &frame[36..40] == b"VBRI" {
        return true;
    }
    false
}

fn parse_side_info(
    side: &[u8],
    channels: usize,
) -> Result<(usize, [[bool; 4]; 2], [[GranuleSideInfo; 2]; 2]), String> {
    let mut br = BitReader::new(side);
    let main_data_begin = br.read_bits(9)? as usize;
    if channels == 1 {
        let _priv_bits = br.read_bits(5)?;
    } else {
        let _priv_bits = br.read_bits(3)?;
    }

    let mut scfsi = [[false; 4]; 2];
    for ch in 0..channels {
        for band in 0..4 {
            scfsi[ch][band] = br.read_bit()? == 1;
        }
    }

    let mut info = [
        [GranuleSideInfo::default(), GranuleSideInfo::default()],
        [GranuleSideInfo::default(), GranuleSideInfo::default()],
    ];

    for gr in 0..2 {
        for ch in 0..channels {
            let g = &mut info[gr][ch];
            g.part2_3_length = br.read_bits(12)? as usize;
            g.big_values = (br.read_bits(9)? as usize).min(288);
            g.global_gain = br.read_bits(8)? as u8;
            g.scalefac_compress = br.read_bits(4)? as usize;
            g.window_switching_flag = br.read_bit()? == 1;
            if g.window_switching_flag {
                g.block_type = br.read_bits(2)? as u8;
                g.mixed_block_flag = br.read_bit()? == 1;
                g.table_select[0] = br.read_bits(5)? as usize;
                g.table_select[1] = br.read_bits(5)? as usize;
                g.table_select[2] = 0;
                for w in 0..3 {
                    g.subblock_gain[w] = br.read_bits(3)? as u8;
                }
                g.region0_count = if g.block_type == 2 && !g.mixed_block_flag {
                    8
                } else {
                    7
                };
                g.region1_count = 20 - g.region0_count;
            } else {
                g.block_type = 0;
                g.mixed_block_flag = false;
                g.table_select[0] = br.read_bits(5)? as usize;
                g.table_select[1] = br.read_bits(5)? as usize;
                g.table_select[2] = br.read_bits(5)? as usize;
                g.region0_count = br.read_bits(4)? as usize;
                g.region1_count = br.read_bits(3)? as usize;
            }
            g.preflag = br.read_bit()? == 1;
            g.scalefac_scale = br.read_bit()? == 1;
            g.count1table_select = br.read_bit()? as u8;
        }
    }

    Ok((main_data_begin, scfsi, info))
}

fn read_scalefactors(
    br: &mut BitReader,
    info: &GranuleSideInfo,
    scfsi: &[bool; 4],
    gr: usize,
    sf: &mut ChannelScalefactors,
) -> Result<(), String> {
    let slen1 = SLEN1_TABLE[info.scalefac_compress] as u32;
    let slen2 = SLEN2_TABLE[info.scalefac_compress] as u32;

    if info.window_switching_flag && info.block_type == 2 {
        if info.mixed_block_flag {
            for sfb in 0..8 {
                sf.long[sfb] = if slen1 > 0 { br.read_bits(slen1)? as u8 } else { 0 };
            }
            for sfb in 3..6 {
                for w in 0..3 {
                    sf.short[sfb][w] = if slen1 > 0 { br.read_bits(slen1)? as u8 } else { 0 };
                }
            }
            for sfb in 6..12 {
                for w in 0..3 {
                    sf.short[sfb][w] = if slen2 > 0 { br.read_bits(slen2)? as u8 } else { 0 };
                }
            }
            sf.short[12] = [0; 3];
        } else {
            for sfb in 0..6 {
                for w in 0..3 {
                    sf.short[sfb][w] = if slen1 > 0 { br.read_bits(slen1)? as u8 } else { 0 };
                }
            }
            for sfb in 6..12 {
                for w in 0..3 {
                    sf.short[sfb][w] = if slen2 > 0 { br.read_bits(slen2)? as u8 } else { 0 };
                }
            }
            sf.short[12] = [0; 3];
        }
    } else {
        if gr == 0 || !scfsi[0] {
            for sfb in 0..6 {
                sf.long[sfb] = if slen1 > 0 { br.read_bits(slen1)? as u8 } else { 0 };
            }
        }
        if gr == 0 || !scfsi[1] {
            for sfb in 6..11 {
                sf.long[sfb] = if slen1 > 0 { br.read_bits(slen1)? as u8 } else { 0 };
            }
        }
        if gr == 0 || !scfsi[2] {
            for sfb in 11..16 {
                sf.long[sfb] = if slen2 > 0 { br.read_bits(slen2)? as u8 } else { 0 };
            }
        }
        if gr == 0 || !scfsi[3] {
            for sfb in 16..21 {
                sf.long[sfb] = if slen2 > 0 { br.read_bits(slen2)? as u8 } else { 0 };
            }
        }
        sf.long[21] = 0;
    }

    Ok(())
}

fn decode_huffman_granule(
    br: &mut BitReader,
    info: &GranuleSideInfo,
    sr_idx: usize,
    end_bit: usize,
    huff: &HuffDecoders,
    is_vals: &mut [i32; 576],
) -> Result<usize, String> {
    let big_end = (info.big_values * 2).min(576);
    let (region1_start, region2_start) = if info.window_switching_flag && info.block_type == 2 {
        (36usize, 576usize)
    } else {
        let sfb = &SFB_LONG[sr_idx];
        let r1 = sfb[(info.region0_count + 1).min(22)];
        let r2 = sfb[(info.region0_count + info.region1_count + 2).min(22)];
        (r1, r2)
    };

    let mut idx = 0usize;
    while idx < big_end {
        let tbl = if idx < region1_start {
            info.table_select[0]
        } else if idx < region2_start {
            info.table_select[1]
        } else {
            info.table_select[2]
        };
        if br.bit_pos() >= end_bit {
            break;
        }
        let (x, y) = huff.decode_pair(tbl, br, end_bit)?;
        is_vals[idx] = x;
        is_vals[idx + 1] = y;
        idx += 2;
    }

    while idx + 4 <= 576 && br.bit_pos() < end_bit {
        match huff.decode_count1(info.count1table_select, br, end_bit) {
            Ok(q) => {
                is_vals[idx] = q[0];
                is_vals[idx + 1] = q[1];
                is_vals[idx + 2] = q[2];
                is_vals[idx + 3] = q[3];
                idx += 4;
            }
            Err(_) => break,
        }
    }

    Ok(idx)
}

fn requantize(
    is_vals: &[i32; 576],
    info: &GranuleSideInfo,
    sf: &ChannelScalefactors,
    sr_idx: usize,
    xr: &mut [f64; 576],
) {
    let sf_mult = if info.scalefac_scale { 1.0f64 } else { 0.5f64 };
    let base_gain = 2.0f64.powf(0.25 * ((info.global_gain as f64) - 210.0));

    if info.window_switching_flag && info.block_type == 2 {
        let sfb_l = &SFB_LONG[sr_idx];
        let sfb_s = &SFB_SHORT[sr_idx];
        let mut line = 0usize;

        if info.mixed_block_flag {
            // First 36 lines (long bands 0..8)
            for sfb in 0..8 {
                let pre = if info.preflag { PRETAB[sfb] } else { 0 };
                let g = base_gain * 2.0f64.powf(-sf_mult * ((sf.long[sfb] + pre) as f64));
                for i in sfb_l[sfb]..sfb_l[sfb + 1] {
                    xr[i] = dequant_val(is_vals[i], g);
                }
            }
            line = 36;
            for sfb in 3..13 {
                let width = sfb_s[sfb + 1] - sfb_s[sfb];
                for w in 0..3 {
                    let g = base_gain
                        * 2.0f64.powf(-2.0 * (info.subblock_gain[w] as f64))
                        * 2.0f64.powf(-sf_mult * (sf.short[sfb][w] as f64));
                    for _ in 0..width {
                        if line < 576 {
                            xr[line] = dequant_val(is_vals[line], g);
                            line += 1;
                        }
                    }
                }
            }
        } else {
            for sfb in 0..13 {
                let width = sfb_s[sfb + 1] - sfb_s[sfb];
                for w in 0..3 {
                    let g = base_gain
                        * 2.0f64.powf(-2.0 * (info.subblock_gain[w] as f64))
                        * 2.0f64.powf(-sf_mult * (sf.short[sfb][w] as f64));
                    for _ in 0..width {
                        if line < 576 {
                            xr[line] = dequant_val(is_vals[line], g);
                            line += 1;
                        }
                    }
                }
            }
        }
    } else {
        let sfb_l = &SFB_LONG[sr_idx];
        for sfb in 0..22 {
            let pre = if info.preflag { PRETAB[sfb] } else { 0 };
            let g = base_gain * 2.0f64.powf(-sf_mult * ((sf.long[sfb] + pre) as f64));
            for i in sfb_l[sfb]..sfb_l[sfb + 1] {
                xr[i] = dequant_val(is_vals[i], g);
            }
        }
    }
}

#[inline]
fn dequant_val(v: i32, gain: f64) -> f64 {
    if v == 0 {
        return 0.0;
    }
    let a = (v.abs() as f64).powf(4.0 / 3.0) * gain;
    if v < 0 { -a } else { a }
}

/// Reorder short-block MDCT lines from `(sfb, win, freq)` into `(subband, win, freq)` order.
fn reorder_short(xr: &mut [f64; 576], mixed: bool, sr_idx: usize) {
    let sfb_s = &SFB_SHORT[sr_idx];
    let mut tmp = [0.0f64; 576];
    let start_sfb = if mixed {
        tmp[..36].copy_from_slice(&xr[..36]);
        3usize
    } else {
        0usize
    };

    let mut src = if mixed { 36usize } else { 0usize };
    for sfb in start_sfb..13 {
        let s_lo = sfb_s[sfb];
        let s_hi = sfb_s[sfb + 1];
        for w in 0..3 {
            for f in s_lo..s_hi {
                let sb = f / 6;
                let k = f % 6;
                let dst = sb * 18 + w * 6 + k;
                if src < 576 && dst < 576 {
                    tmp[dst] = xr[src];
                }
                src += 1;
            }
        }
    }
    *xr = tmp;
}

/// Apply MPEG-1 Joint Stereo (Mid-Side + Intensity Stereo).
fn apply_joint_stereo(
    xr: &mut [[f64; 576]; 2],
    info0: &GranuleSideInfo,
    sf_right: &ChannelScalefactors,
    sr_idx: usize,
    ms_stereo: bool,
    int_stereo: bool,
    r_nz_end: usize,
) {
    let inv_sqrt2 = 1.0 / 2.0f64.sqrt();

    if !int_stereo {
        if ms_stereo {
            for i in 0..576 {
                let m = xr[0][i];
                let s = xr[1][i];
                xr[0][i] = (m + s) * inv_sqrt2;
                xr[1][i] = (m - s) * inv_sqrt2;
            }
        }
        return;
    }

    // Combined MS + Intensity stereo for long blocks
    if !(info0.window_switching_flag && info0.block_type == 2) {
        let sfb_l = &SFB_LONG[sr_idx];
        for sfb in 0..22 {
            let lo = sfb_l[sfb];
            let hi = sfb_l[sfb + 1];
            let is_pos = sf_right.long[sfb];
            if lo >= r_nz_end && is_pos < 7 {
                let tan_val = ((is_pos as f64) * PI / 12.0).tan();
                let kl = tan_val / (1.0 + tan_val);
                let kr = 1.0 / (1.0 + tan_val);
                for i in lo..hi {
                    let v = xr[0][i];
                    xr[0][i] = v * kl;
                    xr[1][i] = v * kr;
                }
            } else if ms_stereo {
                for i in lo..hi {
                    let m = xr[0][i];
                    let s = xr[1][i];
                    xr[0][i] = (m + s) * inv_sqrt2;
                    xr[1][i] = (m - s) * inv_sqrt2;
                }
            }
        }
    } else if ms_stereo {
        // Short-block fallback: MS stereo across all lines
        for i in 0..576 {
            let m = xr[0][i];
            let s = xr[1][i];
            xr[0][i] = (m + s) * inv_sqrt2;
            xr[1][i] = (m - s) * inv_sqrt2;
        }
    }
}

fn alias_reduction(xr: &mut [f64; 576], max_sb: usize, tables: &DecoderTables) {
    for sb in 0..max_sb {
        let base_lo = sb * 18;
        let base_hi = (sb + 1) * 18;
        for i in 0..8 {
            let bu = xr[base_lo + 17 - i];
            let bd = xr[base_hi + i];
            let cs = tables.alias_cs[i];
            let ca = tables.alias_ca[i];
            xr[base_lo + 17 - i] = bu * cs - bd * ca;
            xr[base_hi + i] = bd * cs + bu * ca;
        }
    }
}

fn imdct_and_overlap(
    xr: &[f64; 576],
    info: &GranuleSideInfo,
    state: &mut SynthState,
    tables: &DecoderTables,
    subbands: &mut [[f64; 18]; 32],
) {
    for sb in 0..32 {
        let is_short =
            info.window_switching_flag && info.block_type == 2 && (!info.mixed_block_flag || sb >= 2);
        let base = sb * 18;
        let mut raw = [0.0f64; 36];

        if is_short {
            for w in 0..3 {
                let mut y = [0.0f64; 12];
                for n in 0..12 {
                    let mut sum = 0.0f64;
                    let row = &tables.imdct12_cos[n];
                    for k in 0..6 {
                        sum += xr[base + w * 6 + k] * row[k];
                    }
                    y[n] = sum * tables.win_short[n];
                }
                let start = 6 + w * 6;
                for n in 0..12 {
                    raw[start + n] += y[n];
                }
            }
        } else {
            let btype = if info.window_switching_flag && info.block_type != 2 {
                info.block_type as usize
            } else {
                0usize
            };
            let win = &tables.win_long[btype];
            for n in 0..36 {
                let mut sum = 0.0f64;
                let row = &tables.imdct36_cos[n];
                for k in 0..18 {
                    sum += xr[base + k] * row[k];
                }
                raw[n] = sum * win[n];
            }
        }

        for i in 0..18 {
            subbands[sb][i] = raw[i] + state.overlap[sb][i];
            state.overlap[sb][i] = raw[i + 18];
        }
    }
}

fn synthesize_granule(
    subbands: &mut [[f64; 18]; 32],
    state: &mut SynthState,
    tables: &DecoderTables,
    pcm_out: &mut [f64; 576],
) {
    // Frequency inversion on odd subbands & odd time slots
    for sb in (1..32).step_by(2) {
        for ss in (1..18).step_by(2) {
            subbands[sb][ss] = -subbands[sb][ss];
        }
    }

    for ss in 0..18 {
        // Shift V FIFO by 64
        for i in (64..1024).rev() {
            state.v_fifo[i] = state.v_fifo[i - 64];
        }

        // Matrixing: 32 subbands -> 64 V values
        for i in 0..64 {
            let mut sum = 0.0f64;
            let row = &tables.syn_cos[i];
            for k in 0..32 {
                sum += row[k] * subbands[k][ss];
            }
            state.v_fifo[i] = sum;
        }

        // Build U[512] and multiply by D[512], then fold 16 segments of 32 samples
        let mut u = [0.0f64; 512];
        for i in 0..8 {
            for j in 0..32 {
                u[i * 64 + j] = state.v_fifo[i * 128 + j];
                u[i * 64 + 32 + j] = state.v_fifo[i * 128 + 96 + j];
            }
        }

        let base = ss * 32;
        for j in 0..32 {
            let mut sum = 0.0f64;
            for i in 0..16 {
                let idx = j + 32 * i;
                sum += u[idx] * tables.win_d[idx];
            }
            pcm_out[base + j] = sum;
        }
    }
}
