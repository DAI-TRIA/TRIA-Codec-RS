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
