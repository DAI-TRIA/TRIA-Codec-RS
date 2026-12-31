// TRIA Toolbox Codec - FLAC Module Public Interface
// License: Apache-2.0 (Copyright 2026 DAI0654-TRIA)

pub mod decoder;
pub mod encoder;

use crate::metadata::AudioMetadata;
use crate::n6::N6Stats;
use crate::pcm::PcmBuffer;

/// FLAC encoder configuration.
#[derive(Debug, Clone)]
pub struct FlacEncodeConfig {
    /// Block size in samples per channel (default: 4096).
    pub block_size: usize,
    /// Enable LPC prediction when N6 ternary gate approves (default: true).
    pub enable_lpc: bool,
    /// LPC order when LPC is selected (default: 8, range 1..=12).
    pub lpc_order: usize,
    /// Maximum Rice partition order (default: 4, range 0..=6).
    pub max_partition_order: u32,
    /// Optional Vorbis Comment metadata tags to embed in the FLAC header.
    pub metadata: Option<AudioMetadata>,
}

impl Default for FlacEncodeConfig {
    fn default() -> Self {
        Self {
            block_size: 4096,
            enable_lpc: true,
            lpc_order: 8,
            max_partition_order: 4,
            metadata: None,
        }
    }
}

/// Diagnostic statistics from FLAC encoding, including N6 ternary gate activity.
#[derive(Debug, Clone, Default)]
pub struct FlacEncodeStats {
    pub frames: usize,
    pub total_bytes: usize,
    pub n6_stereo: N6Stats,
    pub n6_predictor: N6Stats,
    pub n6_partition: N6Stats,
}

/// Encode `PcmBuffer` (16-bit or 24-bit, mono or stereo) into a standard FLAC stream.
pub fn encode_flac(pcm: &PcmBuffer, cfg: &FlacEncodeConfig) -> Result<(Vec<u8>, FlacEncodeStats), String> {
    encoder::encode(pcm, cfg)
}

/// Decode a standard FLAC stream into `PcmBuffer`, verifying CRC-8, CRC-16, and STREAMINFO MD5.
pub fn decode_flac(data: &[u8]) -> Result<PcmBuffer, String> {
    let (pcm, _) = decoder::decode_with_metadata(data)?;
    Ok(pcm)
}

/// Decode a standard FLAC stream and return both `PcmBuffer` and optional Vorbis Comment metadata.
pub fn decode_flac_with_metadata(data: &[u8]) -> Result<(PcmBuffer, Option<AudioMetadata>), String> {
    decoder::decode_with_metadata(data)
}

/// Read only the Vorbis Comment metadata from a FLAC stream without decoding audio frames.
pub fn read_flac_metadata(data: &[u8]) -> Result<Option<AudioMetadata>, String> {
    decoder::read_metadata(data)
}
