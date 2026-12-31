// TRIA Toolbox Codec (`tria_codec`)
// Pure-Rust FLAC & MP3 Encoder/Decoder with N6 Ternary Decision Elements
// License: Apache-2.0 (Copyright 2026 DAI0654-TRIA)
//
// Zero external crates, zero C/FFI, zero unsafe code.
// Designed for direct module integration into TRIA-Compute-RS.

#![forbid(unsafe_code)]

pub mod bitstream;
pub mod flac;
pub mod metadata;
pub mod mp3;
pub mod n6;
pub mod pcm;
pub mod resample;

pub use flac::{
    decode_flac, decode_flac_with_metadata, encode_flac, read_flac_metadata, FlacEncodeConfig,
    FlacEncodeStats,
};
pub use metadata::{AudioMetadata, CoverArt};
pub use mp3::{
    decode_mp3, decode_mp3_with_metadata, encode_mp3, read_mp3_metadata, Mp3Bitrate,
    Mp3EncodeConfig, Mp3EncodeStats,
};
pub use n6::{n6_eval, N6Stats, Trit};
pub use pcm::{read_wav, write_wav, PcmBuffer};
pub use resample::{resample_pcm, ResampleInfo};

/// Directly transcode a FLAC bitstream to standard 44.1 kHz MP3 in memory (no intermediate WAV).
///
/// - Automatically inherits Vorbis Comment metadata and embedded `PICTURE` album art from the FLAC
///   stream and writes them as ID3v2.4 (`TIT2`/`TPE1`/…/`APIC`). Any fields set in `cfg.metadata`
///   override the corresponding FLAC fields while preserving the rest.
/// - Automatically resamples non-44.1 kHz inputs (e.g., 48 / 88.2 / 96 / 176.4 / 192 kHz hi-res
///   FLAC) to 44.1 kHz using the band-limited Kaiser-windowed sinc resampler.
pub fn transcode_flac_to_mp3(
    flac_bytes: &[u8],
    cfg: &Mp3EncodeConfig,
) -> Result<(Vec<u8>, Mp3EncodeStats, ResampleInfo), String> {
    let (pcm, flac_meta) = decode_flac_with_metadata(flac_bytes)?;
    let (pcm_44k, resample_info) = resample_pcm(&pcm, 44100)?;
    let merged_meta = match (flac_meta, &cfg.metadata) {
        (Some(base), Some(ov)) => Some(base.merge_overrides(ov)),
        (Some(base), None) => Some(base),
        (None, Some(ov)) => Some(ov.clone()),
        (None, None) => None,
    };
    let mut effective_cfg = cfg.clone();
    effective_cfg.metadata = merged_meta;
    let (mp3_bytes, stats) = encode_mp3(&pcm_44k, &effective_cfg)?;
    Ok((mp3_bytes, stats, resample_info))
}

/// Decode FLAC, MP3, or WAV bytes and optionally resample cleanly for a target DAC rate
/// (e.g., 48000 Hz for Android AudioFlinger / USB DAC, or 44100 Hz) with >85 dB LPF anti-aliasing.
pub fn decode_audio_for_dac(
    input_bytes: &[u8],
    target_rate: Option<u32>,
) -> Result<(PcmBuffer, ResampleInfo), String> {
    let pcm = if input_bytes.len() >= 4 && &input_bytes[0..4] == b"fLaC" {
        decode_flac(input_bytes)?
    } else if input_bytes.len() >= 12
        && &input_bytes[0..4] == b"RIFF"
        && &input_bytes[8..12] == b"WAVE"
    {
        read_wav(input_bytes)?
    } else {
        decode_mp3(input_bytes)?
    };
    let dst_rate = target_rate.unwrap_or(pcm.sample_rate);
    resample_pcm(&pcm, dst_rate)
}

/// Preview any FLAC, MP3, or WAV audio in memory through the TRIA MP3 encoder -> decoder pipeline
/// (no intermediate files on disk), optionally resampling the decoded output to `out_rate` for a DAC.
pub fn preview_via_mp3(
    input_bytes: &[u8],
    cfg: &Mp3EncodeConfig,
    out_rate: Option<u32>,
) -> Result<(PcmBuffer, Mp3EncodeStats, ResampleInfo), String> {
    let (pcm_44k, rs_in) = decode_audio_for_dac(input_bytes, Some(44100))?;
    let mut no_meta_cfg = cfg.clone();
    no_meta_cfg.metadata = None;
    let (mp3_bytes, stats) = encode_mp3(&pcm_44k, &no_meta_cfg)?;
    let dec = decode_mp3(&mp3_bytes)?;
    let dst_rate = out_rate.unwrap_or(44100);
    if dst_rate != dec.sample_rate {
        let (final_pcm, rs_out) = resample_pcm(&dec, dst_rate)?;
        Ok((final_pcm, stats, rs_out))
    } else {
        Ok((dec, stats, rs_in))
    }
}
