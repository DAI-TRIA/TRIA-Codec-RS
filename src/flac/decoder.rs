// TRIA Toolbox Codec - Pure-Rust Standard FLAC Decoder
// License: Apache-2.0 (Copyright 2026 DAI0654-TRIA)

use crate::bitstream::{crc16_flac, crc8_flac, flac_pcm_md5, BitReader};
use crate::metadata::{parse_flac_picture, parse_vorbis_comment_into, AudioMetadata};
use crate::pcm::PcmBuffer;

struct StreamInfo {
    sample_rate: u32,
    channels: u16,
    bits_per_sample: u16,
    total_samples: u64,
    md5: [u8; 16],
}

pub fn read_metadata(data: &[u8]) -> Result<Option<AudioMetadata>, String> {
    if data.len() < 42 || &data[0..4] != b"fLaC" {
        return Err("invalid FLAC stream: missing fLaC magic".to_string());
    }
    let mut pos = 4usize;
    let mut meta = AudioMetadata::default();
    loop {
        if pos + 4 > data.len() {
            return Err("truncated FLAC metadata block header".to_string());
        }
        let header = data[pos];
        let is_last = (header & 0x80) != 0;
        let block_type = header & 0x7F;
        let length = ((data[pos + 1] as usize) << 16)
            | ((data[pos + 2] as usize) << 8)
            | (data[pos + 3] as usize);
        pos += 4;
        if pos + length > data.len() {
            return Err("truncated FLAC metadata block payload".to_string());
        }
        if block_type == 4 {
            parse_vorbis_comment_into(&data[pos..pos + length], &mut meta)?;
        } else if block_type == 6 && meta.cover_art.is_none() {
            meta.cover_art = Some(parse_flac_picture(&data[pos..pos + length])?);
        }
        pos += length;
        if is_last {
            break;
        }
    }
    if meta.is_empty() { Ok(None) } else { Ok(Some(meta)) }
}

pub fn decode_with_metadata(data: &[u8]) -> Result<(PcmBuffer, Option<AudioMetadata>), String> {
    if data.len() < 42 || &data[0..4] != b"fLaC" {
        return Err("invalid FLAC stream: missing fLaC magic".to_string());
    }

    let mut pos = 4usize;
    let mut stream_info: Option<StreamInfo> = None;
    let mut meta_acc = AudioMetadata::default();

    // Parse metadata blocks
    loop {
        if pos + 4 > data.len() {
            return Err("truncated FLAC metadata block header".to_string());
        }
        let header = data[pos];
        let is_last = (header & 0x80) != 0;
        let block_type = header & 0x7F;
        let length = ((data[pos + 1] as usize) << 16)
            | ((data[pos + 2] as usize) << 8)
            | (data[pos + 3] as usize);
        pos += 4;
        if pos + length > data.len() {
            return Err("truncated FLAC metadata block payload".to_string());
        }

        if block_type == 0 {
            if length < 34 {
                return Err("invalid STREAMINFO length".to_string());
            }
            let mut br = BitReader::new(&data[pos..pos + length]);
            let _min_bs = br.read_bits(16)?;
            let _max_bs = br.read_bits(16)?;
            let _min_fs = br.read_bits(24)?;
            let _max_fs = br.read_bits(24)?;
            let sample_rate = br.read_bits(20)? as u32;
            let channels = (br.read_bits(3)? as u16) + 1;
            let bits_per_sample = (br.read_bits(5)? as u16) + 1;
            let total_samples = br.read_bits(36)?;
            let mut md5 = [0u8; 16];
            for b in &mut md5 {
                *b = br.read_bits(8)? as u8;
            }
            stream_info = Some(StreamInfo {
                sample_rate,
                channels,
                bits_per_sample,
                total_samples,
                md5,
            });
        } else if block_type == 4 {
            let _ = parse_vorbis_comment_into(&data[pos..pos + length], &mut meta_acc);
        } else if block_type == 6 && meta_acc.cover_art.is_none() {
            if let Ok(art) = parse_flac_picture(&data[pos..pos + length]) {
                meta_acc.cover_art = Some(art);
            }
        }

        pos += length;
        if is_last {
            break;
        }
    }

    let si = stream_info.ok_or_else(|| "FLAC stream missing STREAMINFO block".to_string())?;
    if si.channels == 0 || si.channels > 2 {
        return Err(format!("FLAC decoder supports 1 or 2 channels, got {}", si.channels));
    }
    if si.bits_per_sample != 16 && si.bits_per_sample != 24 {
        return Err(format!(
            "FLAC decoder supports 16 or 24 bit PCM, got {}",
            si.bits_per_sample
        ));
    }

    let mut samples = Vec::with_capacity((si.total_samples as usize) * (si.channels as usize));
    let mut br = BitReader::new(data);
    br.seek_bit(pos * 8);

    while br.bits_remaining() >= 16 {
        let frame_start_byte = br.byte_pos();
        let sync = br.read_bits(14)?;
        if sync != 0x3FFE {
            return Err(format!(
                "FLAC frame sync mismatch at byte {}: got 0x{:04X}",
                frame_start_byte, sync
            ));
        }
        let reserved1 = br.read_bit()?;
        if reserved1 != 0 {
            return Err("FLAC frame header reserved bit is non-zero".to_string());
        }
        let _blocking_strategy = br.read_bit()?;
        let bs_code = br.read_bits(4)? as u8;
        let sr_code = br.read_bits(4)? as u8;
        let ch_assign = br.read_bits(4)? as u8;
        let ss_code = br.read_bits(3)? as u8;
        let reserved2 = br.read_bit()?;
        if reserved2 != 0 {
            return Err("FLAC frame header second reserved bit is non-zero".to_string());
        }

        // UTF-8 coded frame or sample number
        let _frame_or_sample_num = read_utf8_u64(&mut br)?;

        let block_size = match bs_code {
            1 => 192,
            2..=5 => 576usize << (bs_code - 2),
            6 => (br.read_bits(8)? as usize) + 1,
            7 => (br.read_bits(16)? as usize) + 1,
            8..=15 => 256usize << (bs_code - 8),
            _ => return Err(format!("invalid FLAC blocksize code {}", bs_code)),
        };

        let _frame_sr = match sr_code {
            0 => si.sample_rate,
            1 => 88200,
            2 => 176400,
            3 => 192000,
            4 => 8000,
            5 => 16000,
            6 => 22050,
            7 => 24000,
            8 => 32000,
            9 => 44100,
            10 => 48000,
            11 => 96000,
            12 => (br.read_bits(8)? as u32) * 1000,
            13 => br.read_bits(16)? as u32,
            14 => (br.read_bits(16)? as u32) * 10,
            _ => return Err(format!("invalid FLAC sample rate code {}", sr_code)),
        };

        let frame_bps = match ss_code {
            0 => si.bits_per_sample as u32,
            1 => 8,
            2 => 12,
            4 => 16,
            5 => 20,
            6 => 24,
            _ => return Err(format!("invalid FLAC sample size code {}", ss_code)),
        };

        // Verify header CRC-8
        let hdr_end_byte = br.byte_pos();
        let expected_crc8 = crc8_flac(&data[frame_start_byte..hdr_end_byte]);
        let actual_crc8 = br.read_bits(8)? as u8;
        if expected_crc8 != actual_crc8 {
            return Err(format!(
                "FLAC frame header CRC-8 mismatch at byte {}: expected 0x{:02X}, got 0x{:02X}",
                frame_start_byte, expected_crc8, actual_crc8
            ));
        }

        // Decode subframes
        match ch_assign {
            0 => {
                let ch0 = decode_subframe(&mut br, block_size, frame_bps)?;
                for s in ch0 {
                    samples.push(s as i32);
                }
            }
            1 => {
                let ch0 = decode_subframe(&mut br, block_size, frame_bps)?;
                let ch1 = decode_subframe(&mut br, block_size, frame_bps)?;
                for i in 0..block_size {
                    samples.push(ch0[i] as i32);
                    samples.push(ch1[i] as i32);
                }
            }
            8 => {
                // left-side: ch0 = left, ch1 = side (bps+1)
                let left = decode_subframe(&mut br, block_size, frame_bps)?;
                let side = decode_subframe(&mut br, block_size, frame_bps + 1)?;
                for i in 0..block_size {
                    samples.push(left[i] as i32);
                    samples.push((left[i] - side[i]) as i32);
                }
            }
            9 => {
                // right-side: ch0 = side (bps+1), ch1 = right
                let side = decode_subframe(&mut br, block_size, frame_bps + 1)?;
                let right = decode_subframe(&mut br, block_size, frame_bps)?;
                for i in 0..block_size {
                    samples.push((right[i] + side[i]) as i32);
                    samples.push(right[i] as i32);
                }
            }
            10 => {
                // mid-side: ch0 = mid, ch1 = side (bps+1)
                let mid = decode_subframe(&mut br, block_size, frame_bps)?;
                let side = decode_subframe(&mut br, block_size, frame_bps + 1)?;
                for i in 0..block_size {
                    let s = side[i];
                    let m = (mid[i] << 1) | (s & 1);
                    let l = (m + s) >> 1;
                    let r = (m - s) >> 1;
                    samples.push(l as i32);
                    samples.push(r as i32);
                }
            }
            _ => {
                return Err(format!("unsupported FLAC channel assignment {}", ch_assign));
            }
        }

        // Frame footer CRC-16
        br.align_to_byte();
        let frame_body_end = br.byte_pos();
        let expected_crc16 = crc16_flac(&data[frame_start_byte..frame_body_end]);
        let actual_crc16 = br.read_bits(16)? as u16;
        if expected_crc16 != actual_crc16 {
            return Err(format!(
                "FLAC frame CRC-16 mismatch at byte {}: expected 0x{:04X}, got 0x{:04X}",
                frame_start_byte, expected_crc16, actual_crc16
            ));
        }
    }

    // Verify STREAMINFO MD5 if non-zero
    if si.md5.iter().any(|&b| b != 0) {
        let actual_md5 = flac_pcm_md5(&samples, si.bits_per_sample);
        if actual_md5 != si.md5 {
            return Err("FLAC STREAMINFO MD5 mismatch".to_string());
        }
    }

    let pcm = PcmBuffer::new(si.sample_rate, si.channels, si.bits_per_sample, samples)?;
    let metadata = if meta_acc.is_empty() { None } else { Some(meta_acc) };
    Ok((pcm, metadata))
}

fn read_utf8_u64(br: &mut BitReader) -> Result<u64, String> {
    let b0 = br.read_bits(8)? as u8;
    if (b0 & 0x80) == 0 {
        return Ok(b0 as u64);
    }
    let (extra, mask) = if (b0 & 0xE0) == 0xC0 {
        (1, 0x1Fu8)
    } else if (b0 & 0xF0) == 0xE0 {
        (2, 0x0Fu8)
    } else if (b0 & 0xF8) == 0xF0 {
        (3, 0x07u8)
    } else if (b0 & 0xFC) == 0xF8 {
        (4, 0x03u8)
    } else if (b0 & 0xFE) == 0xFC {
        (5, 0x01u8)
    } else if b0 == 0xFE {
        (6, 0x00u8)
    } else {
        return Err(format!("invalid UTF-8 lead byte 0x{:02X} in FLAC header", b0));
    };
    let mut val = (b0 & mask) as u64;
    for _ in 0..extra {
        let b = br.read_bits(8)? as u8;
        if (b & 0xC0) != 0x80 {
            return Err("invalid UTF-8 continuation byte in FLAC header".to_string());
        }
        val = (val << 6) | ((b & 0x3F) as u64);
    }
    Ok(val)
}

fn decode_subframe(br: &mut BitReader, block_size: usize, mut bps: u32) -> Result<Vec<i64>, String> {
    let pad = br.read_bit()?;
    if pad != 0 {
        return Err("FLAC subframe zero padding bit is non-zero".to_string());
    }
    let sf_type = br.read_bits(6)? as u8;
    let wasted_flag = br.read_bit()?;
    let wasted_bits = if wasted_flag == 1 {
        br.read_unary()? + 1
    } else {
        0
    };
    if wasted_bits >= bps {
        return Err("invalid wasted_bits_per_sample in FLAC subframe".to_string());
    }
    bps -= wasted_bits;

    let mut out = match sf_type {
        0 => {
            // CONSTANT
            let v = br.read_signed(bps)?;
            vec![v; block_size]
        }
        1 => {
            // VERBATIM
            let mut v = Vec::with_capacity(block_size);
            for _ in 0..block_size {
                v.push(br.read_signed(bps)?);
            }
            v
        }
        8..=12 => {
            // FIXED
            let order = (sf_type - 8) as usize;
            if order > block_size {
                return Err("FLAC FIXED order exceeds block_size".to_string());
            }
            let mut v = Vec::with_capacity(block_size);
            for _ in 0..order {
                v.push(br.read_signed(bps)?);
            }
            let residuals = decode_residuals(br, block_size, order)?;
            for (idx, r) in residuals.into_iter().enumerate() {
                let i = order + idx;
                let pred = match order {
                    0 => 0,
                    1 => v[i - 1],
                    2 => 2 * v[i - 1] - v[i - 2],
                    3 => 3 * v[i - 1] - 3 * v[i - 2] + v[i - 3],
                    4 => 4 * v[i - 1] - 6 * v[i - 2] + 4 * v[i - 3] - v[i - 4],
                    _ => 0,
                };
                v.push(pred + r);
            }
            v
        }
        32..=63 => {
            // LPC
            let order = (sf_type - 32 + 1) as usize;
            if order > block_size {
                return Err("FLAC LPC order exceeds block_size".to_string());
            }
            let mut v = Vec::with_capacity(block_size);
            for _ in 0..order {
                v.push(br.read_signed(bps)?);
            }
            let qlp_prec = (br.read_bits(4)? as u32) + 1;
            if qlp_prec == 16 {
                return Err("invalid FLAC LPC precision code 15".to_string());
            }
            let qlp_shift = br.read_signed(5)? as i32;
            let mut coeffs = Vec::with_capacity(order);
            for _ in 0..order {
                coeffs.push(br.read_signed(qlp_prec)?);
            }
            let residuals = decode_residuals(br, block_size, order)?;
            for (idx, r) in residuals.into_iter().enumerate() {
                let i = order + idx;
                let mut sum = 0i64;
                for j in 0..order {
                    sum += coeffs[j] * v[i - 1 - j];
                }
                let pred = if qlp_shift >= 0 {
                    sum >> qlp_shift
                } else {
                    sum << (-qlp_shift)
                };
                v.push(pred + r);
            }
            v
        }
        _ => return Err(format!("invalid/reserved FLAC subframe type {}", sf_type)),
    };

    if wasted_bits > 0 {
        for s in &mut out {
            *s <<= wasted_bits;
        }
    }
    Ok(out)
}

fn decode_residuals(br: &mut BitReader, block_size: usize, pred_order: usize) -> Result<Vec<i64>, String> {
    let method = br.read_bits(2)?;
    let (param_bits, escape_val) = match method {
        0 => (4u32, 15u64),
        1 => (5u32, 31u64),
        _ => return Err(format!("unsupported FLAC residual coding method {}", method)),
    };
    let porder = br.read_bits(4)? as u32;
    let parts = 1usize << porder;
    if block_size % parts != 0 {
        return Err("FLAC block_size not divisible by partition count".to_string());
    }
    let part_len = block_size / parts;
    let mut out = Vec::with_capacity(block_size - pred_order);

    for p in 0..parts {
        let count = if p == 0 {
            if part_len < pred_order {
                return Err("FLAC partition length smaller than predictor order".to_string());
            }
            part_len - pred_order
        } else {
            part_len
        };
        let param = br.read_bits(param_bits)?;
        if param == escape_val {
            let raw_bits = br.read_bits(5)? as u32;
            for _ in 0..count {
                if raw_bits == 0 {
                    out.push(0);
                } else {
                    out.push(br.read_signed(raw_bits)?);
                }
            }
        } else {
            let k = param as u32;
            for _ in 0..count {
                let q = br.read_unary()? as u64;
                let rem = if k > 0 { br.read_bits(k)? } else { 0 };
                let u = (q << k) | rem;
                let signed = if (u & 1) == 0 {
                    (u >> 1) as i64
                } else {
                    -((u >> 1) as i64) - 1
                };
                out.push(signed);
            }
        }
    }
    Ok(out)
}
