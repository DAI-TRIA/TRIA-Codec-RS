// TRIA Toolbox Codec - MP3 (MPEG-1 Layer III) Public API
// License: Apache-2.0 (Copyright 2026 DAI0654-TRIA)

pub mod decoder;
pub mod encoder;
pub mod huffman;
pub mod tables;

use crate::metadata::{parse_id3, AudioMetadata};
use crate::n6::{MultiBeatStats, N6Stats};
use crate::pcm::PcmBuffer;

/// Supported CBR bitrates for the MP3 encoder (MPEG-1 Layer III).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mp3Bitrate {
    Kbps128,
    Kbps192,
    Kbps320,
}

impl Mp3Bitrate {
    pub fn as_kbps(self) -> u32 {
        match self {
            Mp3Bitrate::Kbps128 => 128,
            Mp3Bitrate::Kbps192 => 192,
            Mp3Bitrate::Kbps320 => 320,
        }
    }

    pub fn from_kbps(kbps: u32) -> Result<Self, String> {
        match kbps {
            128 => Ok(Mp3Bitrate::Kbps128),
            192 => Ok(Mp3Bitrate::Kbps192),
            320 => Ok(Mp3Bitrate::Kbps320),
            _ => Err(format!(
                "unsupported MP3 CBR bitrate: {} (supported: 128, 192, 320)",
                kbps
            )),
        }
    }

    pub(crate) fn header_index(self) -> u8 {
        match self {
            Mp3Bitrate::Kbps128 => 9,
            Mp3Bitrate::Kbps192 => 11,
            Mp3Bitrate::Kbps320 => 14,
        }
    }
}

/// Deadzone fluctuation mode for Long-block 0 <-> 1 micro-detail preservation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mp3FluctuationMode {
    /// Fixed bitrate-adaptive deadzone (no fluctuation).
    Fixed,
    /// Uncorrelated white-noise fluctuation (variance-matched to ternary 1/f for A/B testing).
    White,
    /// Independent per-channel 6-octave balanced ternary 1/f fluctuation.
    TernaryPinkIndep,
    /// Localization-linked (L/C/R coherent) 6-octave balanced ternary 1/f fluctuation.
    TernaryPinkLinked,
    /// Unified N6 ternary routing: -1 -> LR indep + indep 1/f, 0 -> LR coupled + linked 1/f, +1 -> MS + fixed.
    TernaryAdaptive,
}

/// Configuration for the TRIA pure-Rust MP3 encoder.
#[derive(Debug, Clone)]
pub struct Mp3EncodeConfig {
    pub bitrate: Mp3Bitrate,
    /// Allow N6 ternary Mid-Side Joint Stereo selection on stereo streams.
    pub allow_ms_stereo: bool,
    /// Allow N6 transient-gated Short block switching (`Start -> Short -> Stop`) for pre-echo suppression.
    pub allow_short_blocks: bool,
    /// Allow 3-beat ternary frame-to-frame bit reservoir (`main_data_begin`, up to 511 bytes).
    pub allow_bit_reservoir: bool,
    /// Allow 2-beat ternary per-band scalefactor shaping (`scalefac_compress`).
    pub allow_multibeat_scalefac: bool,
    /// Reduce zero-deadzone over-rounding and preserve fine micro-detail ripples (even at 128 kbps).
    pub preserve_detail: bool,
    /// Fluctuation mode for the Long-block 0<->1 deadzone (Fixed / White / TernaryPinkIndep / TernaryPinkLinked).
    pub fluctuation_mode: Mp3FluctuationMode,
    /// Allow N6 ternary L/R global_gain & center-band scalefactor coupling on LR stereo frames.
    pub allow_gain_coupling: bool,
    /// Allow closed-loop ternary deadzone feedback (independently for Center & Side components).
    pub allow_deadzone_feedback: bool,
    /// Allow 128 kbps N6 ternary adaptive bandwidth (444 / 480 / 512 lines) in preserve_detail mode.
    pub allow_adaptive_bandwidth: bool,
    /// Optional ID3v2.4 metadata tags (UTF-8) to prepend before the first MP3 frame.
    pub metadata: Option<AudioMetadata>,
}

impl Default for Mp3EncodeConfig {
    fn default() -> Self {
        Self {
            bitrate: Mp3Bitrate::Kbps192,
            allow_ms_stereo: true,
            allow_short_blocks: true,
            allow_bit_reservoir: true,
            allow_multibeat_scalefac: true,
            preserve_detail: true,
            fluctuation_mode: Mp3FluctuationMode::TernaryAdaptive,
            allow_gain_coupling: true,
            allow_deadzone_feedback: true,
            allow_adaptive_bandwidth: true,
            metadata: None,
        }
    }
}

/// Encoding statistics and N6 / multi-beat ternary decision counters.
#[derive(Debug, Clone, Default)]
pub struct Mp3EncodeStats {
    pub frames: usize,
    pub total_bytes: usize,
    pub ms_stereo_frames: usize,
    pub lr_stereo_frames: usize,
    pub short_granules: usize,
    pub max_reservoir_bytes: usize,
    pub scalefac_granules: usize,
    pub coupled_lr_granules: usize,
    pub n6_stereo: N6Stats,
    pub n6_psycho: N6Stats,
    pub n6_bitalloc: N6Stats,
    pub n6_transient: N6Stats,
    pub n6_gain_coupling: N6Stats,
    pub n6_deadzone_fb: N6Stats,
    pub n6_bandwidth: N6Stats,
    pub mb_reservoir: MultiBeatStats,
    pub mb_scalefac: MultiBeatStats,
}

/// Encode PCM audio (16-bit or 24-bit, mono or stereo, 44.1/48/32 kHz) into standard CBR MP3.
pub fn encode_mp3(pcm: &PcmBuffer, cfg: &Mp3EncodeConfig) -> Result<(Vec<u8>, Mp3EncodeStats), String> {
    encoder::encode(pcm, cfg)
}

/// Decode a standard MPEG-1 Layer III MP3 bitstream into 16-bit interleaved PCM.
pub fn decode_mp3(mp3_bytes: &[u8]) -> Result<PcmBuffer, String> {
    decoder::decode(mp3_bytes)
}

/// Read ID3v2 (2.4/2.3) or ID3v1 metadata tags from an MP3 byte stream without decoding audio.
pub fn read_mp3_metadata(mp3_bytes: &[u8]) -> Option<AudioMetadata> {
    parse_id3(mp3_bytes)
}

/// Decode an MP3 bitstream and return both 16-bit PCM and any embedded ID3 metadata.
pub fn decode_mp3_with_metadata(mp3_bytes: &[u8]) -> Result<(PcmBuffer, Option<AudioMetadata>), String> {
    let meta = parse_id3(mp3_bytes);
    let pcm = decoder::decode(mp3_bytes)?;
    Ok((pcm, meta))
}
