// TRIA Toolbox Codec - PCM Buffer & Minimal WAV Helper
// License: Apache-2.0 (Copyright 2026 DAI0654-TRIA)
//
// Core codec API operates purely on `PcmBuffer` (de-interleaved or interleaved i32/f32),
// so TRIA Compute RS can plug in its own WAV/audio I/O directly.
// A minimal RIFF/WAVE reader & writer is also provided for CLI and verification.

/// Uncompressed PCM audio container used as the exchange format for FLAC and MP3 codecs.
///
/// Samples are stored interleaved (`[L0, R0, L1, R1, ...]` for stereo, `[S0, S1, ...]` for mono)
/// as signed `i32` values in the native bit-depth range:
/// - 16-bit: `-32768..=32767`
/// - 24-bit: `-8388608..=8388607`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PcmBuffer {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
    pub samples: Vec<i32>,
}

impl PcmBuffer {
    pub fn new(sample_rate: u32, channels: u16, bits_per_sample: u16, samples: Vec<i32>) -> Result<Self, String> {
        if sample_rate == 0 {
            return Err("sample_rate must be > 0".to_string());
        }
        if channels == 0 || channels > 2 {
            return Err(format!("unsupported channel count: {} (supported: 1 or 2)", channels));
        }
        if bits_per_sample != 16 && bits_per_sample != 24 {
            return Err(format!(
                "unsupported bits_per_sample: {} (supported: 16 or 24)",
                bits_per_sample
            ));
        }
        if samples.len() % (channels as usize) != 0 {
            return Err("sample count is not a multiple of channel count".to_string());
        }
        Ok(Self {
            sample_rate,
            channels,
            bits_per_sample,
            samples,
        })
    }

    /// Number of multi-channel frames (samples per channel).
    pub fn num_frames(&self) -> usize {
        self.samples.len() / (self.channels as usize)
    }

    /// Convert to interleaved `f32` in `[-1.0, 1.0)`.
    pub fn to_f32_interleaved(&self) -> Vec<f32> {
        let scale = match self.bits_per_sample {
            16 => 1.0f32 / 32768.0f32,
            24 => 1.0f32 / 8388608.0f32,
            _ => 1.0f32 / 32768.0f32,
        };
        self.samples.iter().map(|&s| (s as f32) * scale).collect()
    }

    /// Convert to planar (per-channel) `f64` in `[-1.0, 1.0)`.
    pub fn to_f64_planar(&self) -> Vec<Vec<f64>> {
        let chs = self.channels as usize;
        let frames = self.num_frames();
        let scale = match self.bits_per_sample {
            16 => 1.0f64 / 32768.0f64,
            24 => 1.0f64 / 8388608.0f64,
            _ => 1.0f64 / 32768.0f64,
        };
        let mut out = vec![Vec::with_capacity(frames); chs];
        for f in 0..frames {
            for c in 0..chs {
                out[c].push((self.samples[f * chs + c] as f64) * scale);
            }
        }
        out
    }

    /// Construct a `PcmBuffer` from interleaved `f32` in `[-1.0, 1.0]`.
    pub fn from_f32_interleaved(
        sample_rate: u32,
        channels: u16,
        bits_per_sample: u16,
        data: &[f32],
    ) -> Result<Self, String> {
        let (scale, min_v, max_v) = match bits_per_sample {
            16 => (32768.0f64, -32768i32, 32767i32),
            24 => (8388608.0f64, -8388608i32, 8388607i32),
            _ => return Err(format!("unsupported bits_per_sample: {}", bits_per_sample)),
        };
        let samples = data
            .iter()
            .map(|&x| {
                let v = ((x as f64) * scale).round() as i64;
                v.clamp(min_v as i64, max_v as i64) as i32
            })
            .collect();
        Self::new(sample_rate, channels, bits_per_sample, samples)
    }

    /// Construct a `PcmBuffer` from planar `f64` in `[-1.0, 1.0]`.
    pub fn from_f64_planar(
        sample_rate: u32,
        bits_per_sample: u16,
        planar: &[Vec<f64>],
    ) -> Result<Self, String> {
        let chs = planar.len();
        if chs == 0 || chs > 2 {
            return Err(format!("unsupported channel count: {}", chs));
        }
        let frames = planar[0].len();
        for ch in planar {
            if ch.len() != frames {
                return Err("planar channels have mismatched lengths".to_string());
            }
        }
        let (scale, min_v, max_v) = match bits_per_sample {
            16 => (32768.0f64, -32768i32, 32767i32),
            24 => (8388608.0f64, -8388608i32, 8388607i32),
            _ => return Err(format!("unsupported bits_per_sample: {}", bits_per_sample)),
        };
        let mut samples = Vec::with_capacity(frames * chs);
        for f in 0..frames {
            for ch in planar {
                let v = (ch[f] * scale).round() as i64;
                samples.push(v.clamp(min_v as i64, max_v as i64) as i32);
            }
        }
        Self::new(sample_rate, chs as u16, bits_per_sample, samples)
    }
}

/// Minimal WAV parser (PCM 16-bit / 24-bit, mono / stereo) for CLI and self-tests.
pub fn read_wav(bytes: &[u8]) -> Result<PcmBuffer, String> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("invalid WAV header (expected RIFF/WAVE)".to_string());
    }
    let mut pos = 12usize;
    let mut audio_format = 0u16;
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut bits_per_sample = 0u16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        pos += 8;
        if pos + size > bytes.len() {
            return Err("truncated WAV chunk".to_string());
        }
        if id == b"fmt " && size >= 16 {
            audio_format = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]);
            channels = u16::from_le_bytes([bytes[pos + 2], bytes[pos + 3]]);
            sample_rate = u32::from_le_bytes([
                bytes[pos + 4],
                bytes[pos + 5],
                bytes[pos + 6],
                bytes[pos + 7],
            ]);
            bits_per_sample = u16::from_le_bytes([bytes[pos + 14], bytes[pos + 15]]);
        } else if id == b"data" {
            data_slice = Some(&bytes[pos..pos + size]);
        }
        pos += size + (size & 1);
    }

    if audio_format != 1 {
        return Err(format!("unsupported WAV format tag {} (only PCM=1 supported)", audio_format));
    }
    let raw = data_slice.ok_or_else(|| "WAV missing data chunk".to_string())?;
    let samples = match bits_per_sample {
        16 => {
            if raw.len() % 2 != 0 {
                return Err("16-bit WAV data length is odd".to_string());
            }
            raw.chunks_exact(2)
                .map(|c| i16::from_le_bytes([c[0], c[1]]) as i32)
                .collect()
        }
        24 => {
            if raw.len() % 3 != 0 {
                return Err("24-bit WAV data length is not a multiple of 3".to_string());
            }
            raw.chunks_exact(3)
                .map(|c| {
                    let v = (c[0] as i32) | ((c[1] as i32) << 8) | ((c[2] as i32) << 16);
                    if (v & 0x0080_0000) != 0 {
                        v | !0x00FF_FFFF
                    } else {
                        v
                    }
                })
                .collect()
        }
        _ => return Err(format!("unsupported WAV bit depth: {}", bits_per_sample)),
    };

    PcmBuffer::new(sample_rate, channels, bits_per_sample, samples)
}

/// Minimal WAV writer (PCM 16-bit / 24-bit, mono / stereo) for CLI and self-tests.
pub fn write_wav(pcm: &PcmBuffer) -> Result<Vec<u8>, String> {
    let bytes_per_sample = (pcm.bits_per_sample / 8) as u32;
    let data_bytes = (pcm.samples.len() as u32) * bytes_per_sample;
    let byte_rate = pcm.sample_rate * (pcm.channels as u32) * bytes_per_sample;
    let block_align = pcm.channels * (bytes_per_sample as u16);

    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&pcm.channels.to_le_bytes());
    out.extend_from_slice(&pcm.sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&pcm.bits_per_sample.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    match pcm.bits_per_sample {
        16 => {
            for &s in &pcm.samples {
                let v = s.clamp(-32768, 32767) as i16;
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        24 => {
            for &s in &pcm.samples {
                let v = s.clamp(-8388608, 8388607);
                out.push((v & 0xFF) as u8);
                out.push(((v >> 8) & 0xFF) as u8);
                out.push(((v >> 16) & 0xFF) as u8);
            }
        }
        _ => return Err(format!("unsupported bit depth: {}", pcm.bits_per_sample)),
    }
    Ok(out)
}
