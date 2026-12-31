// TRIA Toolbox Codec - Pure-Rust Audio Metadata (ID3v2.4/v2.3/v1 & FLAC Vorbis Comment / PICTURE)
// License: Apache-2.0 (Copyright 2026 DAI0654-TRIA)
//
// Zero external crates, zero unsafe code.
// - MP3: Writes standard ID3v2.4 (UTF-8 + APIC cover art); reads ID3v2.4, ID3v2.3, and ID3v1.
// - FLAC: Writes and reads standard VORBIS_COMMENT (type 4) and PICTURE (type 6) metadata blocks.

/// Embedded cover art / album artwork (`APIC` in ID3v2, `PICTURE` block type 6 in FLAC).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverArt {
    /// MIME type, e.g. `"image/jpeg"` or `"image/png"`.
    pub mime_type: String,
    /// ID3v2 / FLAC picture type (`3` = Front Cover).
    pub picture_type: u8,
    /// Optional short description (UTF-8).
    pub description: String,
    /// Raw encoded image bytes (PNG, JPEG, etc.).
    pub data: Vec<u8>,
}

impl CoverArt {
    /// Construct a Front Cover (`picture_type = 3`) by auto-detecting the MIME type from magic bytes.
    pub fn from_bytes(data: Vec<u8>) -> Self {
        let mime_type = detect_image_mime(&data).to_string();
        Self {
            mime_type,
            picture_type: 3,
            description: String::new(),
            data,
        }
    }
}

/// Detect common image MIME types from magic bytes.
pub fn detect_image_mime(data: &[u8]) -> &'static str {
    if data.len() >= 8 && &data[0..8] == b"\x89PNG\r\n\x1a\n" {
        "image/png"
    } else if data.len() >= 3 && data[0] == 0xFF && data[1] == 0xD8 && data[2] == 0xFF {
        "image/jpeg"
    } else if data.len() >= 6 && (&data[0..6] == b"GIF87a" || &data[0..6] == b"GIF89a") {
        "image/gif"
    } else if data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "application/octet-stream"
    }
}

/// Parse basic `(width, height, color_depth)` from PNG/JPEG headers for FLAC PICTURE block.
/// Returns `(0, 0, 0)` if unrecognized (permitted by the FLAC specification).
fn probe_image_dimensions(data: &[u8]) -> (u32, u32, u32) {
    // PNG IHDR chunk: 8-byte sig + 4-byte len + "IHDR" + 4-byte W + 4-byte H + bit_depth + color_type
    if data.len() >= 26 && &data[0..8] == b"\x89PNG\r\n\x1a\n" && &data[12..16] == b"IHDR" {
        let w = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
        let h = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
        let bit_depth = data[24] as u32;
        let color_type = data[25];
        let channels = match color_type {
            0 => 1,
            2 => 3,
            3 => 1,
            4 => 2,
            6 => 4,
            _ => 3,
        };
        return (w, h, bit_depth * channels);
    }
    // JPEG SOF0/SOF1/SOF2 marker scan
    if data.len() >= 4 && data[0] == 0xFF && data[1] == 0xD8 {
        let mut i = 2usize;
        while i + 4 <= data.len() {
            if data[i] != 0xFF {
                break;
            }
            while i < data.len() && data[i] == 0xFF {
                i += 1;
            }
            if i >= data.len() {
                break;
            }
            let marker = data[i];
            i += 1;
            if marker == 0xD9 || marker == 0xDA {
                break;
            }
            if i + 2 > data.len() {
                break;
            }
            let seg_len = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
            if seg_len < 2 || i + seg_len > data.len() {
                break;
            }
            if matches!(marker, 0xC0 | 0xC1 | 0xC2) && seg_len >= 9 {
                let precision = data[i + 2] as u32;
                let h = u16::from_be_bytes([data[i + 3], data[i + 4]]) as u32;
                let w = u16::from_be_bytes([data[i + 5], data[i + 6]]) as u32;
                let comps = data[i + 7] as u32;
                return (w, h, precision * comps);
            }
            i += seg_len;
        }
    }
    (0, 0, 0)
}

/// Common audio metadata shared by MP3 (ID3) and FLAC (Vorbis Comment + PICTURE).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AudioMetadata {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub track: Option<String>,
    pub year: Option<String>,
    pub genre: Option<String>,
    pub comment: Option<String>,
    /// Additional user-defined tags (`TXXX` in ID3v2, `KEY=VALUE` in Vorbis Comment).
    pub extra: Vec<(String, String)>,
    /// Optional embedded album art (`APIC` in ID3v2, `PICTURE` block type 6 in FLAC).
    pub cover_art: Option<CoverArt>,
}

impl AudioMetadata {
    pub fn is_empty(&self) -> bool {
        self.has_no_text_tags() && self.cover_art.is_none()
    }

    pub fn has_no_text_tags(&self) -> bool {
        self.title.is_none()
            && self.artist.is_none()
            && self.album.is_none()
            && self.track.is_none()
            && self.year.is_none()
            && self.genre.is_none()
            && self.comment.is_none()
            && self.extra.is_empty()
    }

    /// Return a new `AudioMetadata` inheriting all fields from `self`,
    /// overriding any field that is `Some` (or non-empty `extra`) in `overrides`.
    pub fn merge_overrides(&self, overrides: &AudioMetadata) -> AudioMetadata {
        let mut out = self.clone();
        if overrides.title.is_some() { out.title = overrides.title.clone(); }
        if overrides.artist.is_some() { out.artist = overrides.artist.clone(); }
        if overrides.album.is_some() { out.album = overrides.album.clone(); }
        if overrides.track.is_some() { out.track = overrides.track.clone(); }
        if overrides.year.is_some() { out.year = overrides.year.clone(); }
        if overrides.genre.is_some() { out.genre = overrides.genre.clone(); }
        if overrides.comment.is_some() { out.comment = overrides.comment.clone(); }
        if !overrides.extra.is_empty() {
            for (k, v) in &overrides.extra {
                if let Some(existing) = out.extra.iter_mut().find(|(ek, _)| ek.eq_ignore_ascii_case(k)) {
                    existing.1 = v.clone();
                } else {
                    out.extra.push((k.clone(), v.clone()));
                }
            }
        }
        if overrides.cover_art.is_some() {
            out.cover_art = overrides.cover_art.clone();
        }
        out
    }
}

/// Encode a 28-bit unsigned integer into 4 synchsafe bytes (ID3v2.4).
#[inline]
fn to_synchsafe(val: usize) -> [u8; 4] {
    [
        ((val >> 21) & 0x7F) as u8,
        ((val >> 14) & 0x7F) as u8,
        ((val >> 7) & 0x7F) as u8,
        (val & 0x7F) as u8,
    ]
}

/// Decode 4 synchsafe bytes into a 28-bit unsigned integer.
#[inline]
fn from_synchsafe(b: &[u8]) -> usize {
    (((b[0] & 0x7F) as usize) << 21)
        | (((b[1] & 0x7F) as usize) << 14)
        | (((b[2] & 0x7F) as usize) << 7)
        | ((b[3] & 0x7F) as usize)
}

/// Encode `AudioMetadata` (including optional `APIC` cover art) as a standard ID3v2.4.0 header block.
pub fn encode_id3v24(meta: &AudioMetadata) -> Vec<u8> {
    if meta.is_empty() {
        return Vec::new();
    }

    let mut body = Vec::new();

    let mut push_text_frame = |id: &[u8; 4], text: &str| {
        let bytes = text.as_bytes();
        let size = 1 + bytes.len();
        body.extend_from_slice(id);
        body.extend_from_slice(&to_synchsafe(size));
        body.extend_from_slice(&[0x00, 0x00]);
        body.push(0x03); // UTF-8
        body.extend_from_slice(bytes);
    };

    if let Some(ref v) = meta.title {
        push_text_frame(b"TIT2", v);
    }
    if let Some(ref v) = meta.artist {
        push_text_frame(b"TPE1", v);
    }
    if let Some(ref v) = meta.album {
        push_text_frame(b"TALB", v);
    }
    if let Some(ref v) = meta.track {
        push_text_frame(b"TRCK", v);
    }
    if let Some(ref v) = meta.year {
        push_text_frame(b"TDRC", v);
    }
    if let Some(ref v) = meta.genre {
        push_text_frame(b"TCON", v);
    }
    if let Some(ref v) = meta.comment {
        let bytes = v.as_bytes();
        let size = 1 + 3 + 1 + bytes.len();
        body.extend_from_slice(b"COMM");
        body.extend_from_slice(&to_synchsafe(size));
        body.extend_from_slice(&[0x00, 0x00]);
        body.push(0x03); // UTF-8
        body.extend_from_slice(b"eng");
        body.push(0x00);
        body.extend_from_slice(bytes);
    }
    for (k, v) in &meta.extra {
        let kb = k.as_bytes();
        let vb = v.as_bytes();
        let size = 1 + kb.len() + 1 + vb.len();
        body.extend_from_slice(b"TXXX");
        body.extend_from_slice(&to_synchsafe(size));
        body.extend_from_slice(&[0x00, 0x00]);
        body.push(0x03); // UTF-8
        body.extend_from_slice(kb);
        body.push(0x00);
        body.extend_from_slice(vb);
    }
    if let Some(ref art) = meta.cover_art {
        if !art.data.is_empty() {
            let mime_b = art.mime_type.as_bytes();
            let desc_b = art.description.as_bytes();
            // encoding (1) + mime + 0x00 + pic_type (1) + desc + 0x00 + image data
            let size = 1 + mime_b.len() + 1 + 1 + desc_b.len() + 1 + art.data.len();
            body.extend_from_slice(b"APIC");
            body.extend_from_slice(&to_synchsafe(size));
            body.extend_from_slice(&[0x00, 0x00]);
            body.push(0x03); // UTF-8
            body.extend_from_slice(mime_b);
            body.push(0x00);
            body.push(art.picture_type);
            body.extend_from_slice(desc_b);
            body.push(0x00);
            body.extend_from_slice(&art.data);
        }
    }

    let mut out = Vec::with_capacity(10 + body.len());
    out.extend_from_slice(b"ID3");
    out.push(0x04); // ID3v2.4
    out.push(0x00);
    out.push(0x00);
    out.extend_from_slice(&to_synchsafe(body.len()));
    out.extend_from_slice(&body);
    out
}

/// Parse ID3v2.3 / ID3v2.4 (including `APIC` cover art) or fallback ID3v1 metadata from an MP3 byte slice.
pub fn parse_id3(data: &[u8]) -> Option<AudioMetadata> {
    if data.len() >= 10 && &data[0..3] == b"ID3" {
        let version = data[3];
        if version == 3 || version == 4 {
            let tag_size = from_synchsafe(&data[6..10]);
            let end = (10 + tag_size).min(data.len());
            let mut pos = 10usize;

            if (data[5] & 0x40) != 0 && pos + 4 <= end {
                let ext_size = if version == 4 {
                    from_synchsafe(&data[pos..pos + 4])
                } else {
                    4 + u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]])
                        as usize
                };
                pos = (pos + ext_size).min(end);
            }

            let mut meta = AudioMetadata::default();
            while pos + 10 <= end {
                let fid = &data[pos..pos + 4];
                if fid[0] == 0 {
                    break;
                }
                let fsize = if version == 4 {
                    from_synchsafe(&data[pos + 4..pos + 8])
                } else {
                    u32::from_be_bytes([
                        data[pos + 4],
                        data[pos + 5],
                        data[pos + 6],
                        data[pos + 7],
                    ]) as usize
                };
                pos += 10;
                if fsize == 0 || pos + fsize > end {
                    break;
                }
                let payload = &data[pos..pos + fsize];
                pos += fsize;

                match fid {
                    b"TIT2" => meta.title = decode_id3_text_frame(payload),
                    b"TPE1" => meta.artist = decode_id3_text_frame(payload),
                    b"TALB" => meta.album = decode_id3_text_frame(payload),
                    b"TRCK" => meta.track = decode_id3_text_frame(payload),
                    b"TDRC" | b"TYER" => meta.year = decode_id3_text_frame(payload),
                    b"TCON" => meta.genre = decode_id3_text_frame(payload),
                    b"COMM" => meta.comment = decode_id3_comm_frame(payload),
                    b"TXXX" => {
                        if let Some((k, v)) = decode_id3_txxx_frame(payload) {
                            meta.extra.push((k, v));
                        }
                    }
                    b"APIC" => {
                        if meta.cover_art.is_none() {
                            meta.cover_art = decode_id3_apic_frame(payload);
                        }
                    }
                    _ => {}
                }
            }
            if !meta.is_empty() {
                return Some(meta);
            }
        }
    }

    // Fallback: trailing ID3v1 tag (128 bytes starting with "TAG")
    if data.len() >= 128 && &data[data.len() - 128..data.len() - 125] == b"TAG" {
        let tag = &data[data.len() - 128..];
        let mut meta = AudioMetadata::default();
        meta.title = decode_latin1_trimmed(&tag[3..33]);
        meta.artist = decode_latin1_trimmed(&tag[33..63]);
        meta.album = decode_latin1_trimmed(&tag[63..93]);
        meta.year = decode_latin1_trimmed(&tag[93..97]);
        if tag[125] == 0 && tag[126] != 0 {
            meta.comment = decode_latin1_trimmed(&tag[97..125]);
            meta.track = Some(tag[126].to_string());
        } else {
            meta.comment = decode_latin1_trimmed(&tag[97..127]);
        }
        if !meta.is_empty() {
            return Some(meta);
        }
    }

    None
}

fn decode_latin1_trimmed(b: &[u8]) -> Option<String> {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    let s: String = b[..end].iter().map(|&c| c as char).collect();
    let trimmed = s.trim_end().to_string();
    if trimmed.is_empty() { None } else { Some(trimmed) }
}

fn decode_id3_string(enc: u8, bytes: &[u8]) -> String {
    match enc {
        0 => {
            let end = bytes.iter().position(|&c| c == 0).unwrap_or(bytes.len());
            bytes[..end].iter().map(|&c| c as char).collect()
        }
        1 => {
            if bytes.len() < 2 {
                return String::new();
            }
            let (le, slice) = if bytes[0] == 0xFF && bytes[1] == 0xFE {
                (true, &bytes[2..])
            } else if bytes[0] == 0xFE && bytes[1] == 0xFF {
                (false, &bytes[2..])
            } else {
                (true, bytes)
            };
            decode_utf16_bytes(slice, le)
        }
        2 => decode_utf16_bytes(bytes, false),
        3 => {
            let end = bytes.iter().position(|&c| c == 0).unwrap_or(bytes.len());
            String::from_utf8_lossy(&bytes[..end]).into_owned()
        }
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn decode_utf16_bytes(slice: &[u8], little_endian: bool) -> String {
    let mut u16s = Vec::with_capacity(slice.len() / 2);
    for pair in slice.chunks_exact(2) {
        let code = if little_endian {
            u16::from_le_bytes([pair[0], pair[1]])
        } else {
            u16::from_be_bytes([pair[0], pair[1]])
        };
        if code == 0 {
            break;
        }
        u16s.push(code);
    }
    String::from_utf16_lossy(&u16s)
}

fn split_id3_terminated(enc: u8, bytes: &[u8]) -> (&[u8], &[u8]) {
    if enc == 1 || enc == 2 {
        let mut i = 0usize;
        while i + 1 < bytes.len() {
            if bytes[i] == 0 && bytes[i + 1] == 0 {
                return (&bytes[..i], &bytes[i + 2..]);
            }
            i += 2;
        }
        (bytes, &[])
    } else if let Some(pos) = bytes.iter().position(|&c| c == 0) {
        (&bytes[..pos], &bytes[pos + 1..])
    } else {
        (bytes, &[])
    }
}

fn decode_id3_text_frame(payload: &[u8]) -> Option<String> {
    if payload.is_empty() {
        return None;
    }
    let s = decode_id3_string(payload[0], &payload[1..]);
    if s.is_empty() { None } else { Some(s) }
}

fn decode_id3_comm_frame(payload: &[u8]) -> Option<String> {
    if payload.len() < 4 {
        return None;
    }
    let enc = payload[0];
    let (_short_desc, body) = split_id3_terminated(enc, &payload[4..]);
    let s = decode_id3_string(enc, body);
    if s.is_empty() { None } else { Some(s) }
}

fn decode_id3_txxx_frame(payload: &[u8]) -> Option<(String, String)> {
    if payload.is_empty() {
        return None;
    }
    let enc = payload[0];
    let (desc, val) = split_id3_terminated(enc, &payload[1..]);
    let k = decode_id3_string(enc, desc);
    let v = decode_id3_string(enc, val);
    if k.is_empty() && v.is_empty() {
        None
    } else {
        Some((k, v))
    }
}

fn decode_id3_apic_frame(payload: &[u8]) -> Option<CoverArt> {
    if payload.len() < 4 {
        return None;
    }
    let enc = payload[0];
    let rest = &payload[1..];
    let mime_end = rest.iter().position(|&b| b == 0)?;
    let mime_type = String::from_utf8_lossy(&rest[..mime_end]).into_owned();
    let after_mime = &rest[mime_end + 1..];
    if after_mime.is_empty() {
        return None;
    }
    let picture_type = after_mime[0];
    let (desc_bytes, img_bytes) = split_id3_terminated(enc, &after_mime[1..]);
    if img_bytes.is_empty() {
        return None;
    }
    let description = decode_id3_string(enc, desc_bytes);
    Some(CoverArt {
        mime_type: if mime_type.is_empty() {
            detect_image_mime(img_bytes).to_string()
        } else {
            mime_type
        },
        picture_type,
        description,
        data: img_bytes.to_vec(),
    })
}

/// Encode `AudioMetadata` text fields as a standard FLAC `VORBIS_COMMENT` block payload.
pub fn encode_vorbis_comment(meta: &AudioMetadata, vendor: &str) -> Vec<u8> {
    let mut entries: Vec<String> = Vec::new();
    if let Some(ref v) = meta.title {
        entries.push(format!("TITLE={}", v));
    }
    if let Some(ref v) = meta.artist {
        entries.push(format!("ARTIST={}", v));
    }
    if let Some(ref v) = meta.album {
        entries.push(format!("ALBUM={}", v));
    }
    if let Some(ref v) = meta.track {
        entries.push(format!("TRACKNUMBER={}", v));
    }
    if let Some(ref v) = meta.year {
        entries.push(format!("DATE={}", v));
    }
    if let Some(ref v) = meta.genre {
        entries.push(format!("GENRE={}", v));
    }
    if let Some(ref v) = meta.comment {
        entries.push(format!("COMMENT={}", v));
    }
    for (k, v) in &meta.extra {
        entries.push(format!("{}={}", k.to_ascii_uppercase(), v));
    }

    let vendor_bytes = vendor.as_bytes();
    let mut out = Vec::new();
    out.extend_from_slice(&(vendor_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(vendor_bytes);
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for e in &entries {
        let eb = e.as_bytes();
        out.extend_from_slice(&(eb.len() as u32).to_le_bytes());
        out.extend_from_slice(eb);
    }
    out
}

/// Parse a FLAC `VORBIS_COMMENT` block payload into `AudioMetadata` (merges into `meta`).
pub fn parse_vorbis_comment_into(payload: &[u8], meta: &mut AudioMetadata) -> Result<(), String> {
    if payload.len() < 8 {
        return Err("truncated VORBIS_COMMENT block".to_string());
    }
    let vendor_len = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize;
    let mut pos = 4 + vendor_len;
    if pos + 4 > payload.len() {
        return Err("truncated VORBIS_COMMENT vendor string".to_string());
    }
    let count = u32::from_le_bytes([
        payload[pos],
        payload[pos + 1],
        payload[pos + 2],
        payload[pos + 3],
    ]) as usize;
    pos += 4;

    for _ in 0..count {
        if pos + 4 > payload.len() {
            return Err("truncated VORBIS_COMMENT entry length".to_string());
        }
        let len = u32::from_le_bytes([
            payload[pos],
            payload[pos + 1],
            payload[pos + 2],
            payload[pos + 3],
        ]) as usize;
        pos += 4;
        if pos + len > payload.len() {
            return Err("truncated VORBIS_COMMENT entry body".to_string());
        }
        let entry = String::from_utf8_lossy(&payload[pos..pos + len]);
        pos += len;

        if let Some(eq) = entry.find('=') {
            let key = entry[..eq].to_ascii_uppercase();
            let val = entry[eq + 1..].to_string();
            match key.as_str() {
                "TITLE" => meta.title = Some(val),
                "ARTIST" => meta.artist = Some(val),
                "ALBUM" => meta.album = Some(val),
                "TRACKNUMBER" => meta.track = Some(val),
                "DATE" | "YEAR" => meta.year = Some(val),
                "GENRE" => meta.genre = Some(val),
                "COMMENT" | "DESCRIPTION" => meta.comment = Some(val),
                _ => meta.extra.push((key, val)),
            }
        }
    }

    Ok(())
}

/// Encode `CoverArt` as a standard FLAC `PICTURE` metadata block payload (block type 6).
pub fn encode_flac_picture(art: &CoverArt) -> Vec<u8> {
    let mime_b = art.mime_type.as_bytes();
    let desc_b = art.description.as_bytes();
    let (w, h, depth) = probe_image_dimensions(&art.data);

    let mut out = Vec::with_capacity(32 + mime_b.len() + desc_b.len() + art.data.len());
    out.extend_from_slice(&(art.picture_type as u32).to_be_bytes());
    out.extend_from_slice(&(mime_b.len() as u32).to_be_bytes());
    out.extend_from_slice(mime_b);
    out.extend_from_slice(&(desc_b.len() as u32).to_be_bytes());
    out.extend_from_slice(desc_b);
    out.extend_from_slice(&w.to_be_bytes());
    out.extend_from_slice(&h.to_be_bytes());
    out.extend_from_slice(&depth.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes()); // indexed_colors = 0
    out.extend_from_slice(&(art.data.len() as u32).to_be_bytes());
    out.extend_from_slice(&art.data);
    out
}

/// Parse a FLAC `PICTURE` metadata block payload (block type 6) into `CoverArt`.
pub fn parse_flac_picture(payload: &[u8]) -> Result<CoverArt, String> {
    if payload.len() < 32 {
        return Err("truncated FLAC PICTURE block".to_string());
    }
    let mut pos = 0usize;
    let pic_type = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) as u8;
    pos += 4;

    let mime_len = u32::from_be_bytes([payload[pos], payload[pos + 1], payload[pos + 2], payload[pos + 3]]) as usize;
    pos += 4;
    if pos + mime_len + 4 > payload.len() {
        return Err("truncated FLAC PICTURE mime".to_string());
    }
    let mime_type = String::from_utf8_lossy(&payload[pos..pos + mime_len]).into_owned();
    pos += mime_len;

    let desc_len = u32::from_be_bytes([payload[pos], payload[pos + 1], payload[pos + 2], payload[pos + 3]]) as usize;
    pos += 4;
    if pos + desc_len + 20 > payload.len() {
        return Err("truncated FLAC PICTURE description".to_string());
    }
    let description = String::from_utf8_lossy(&payload[pos..pos + desc_len]).into_owned();
    pos += desc_len;

    // Skip width (4), height (4), color_depth (4), indexed_colors (4)
    pos += 16;

    let data_len = u32::from_be_bytes([payload[pos], payload[pos + 1], payload[pos + 2], payload[pos + 3]]) as usize;
    pos += 4;
    if pos + data_len > payload.len() {
        return Err("truncated FLAC PICTURE image data".to_string());
    }
    let data = payload[pos..pos + data_len].to_vec();

    Ok(CoverArt {
        mime_type,
        picture_type: pic_type,
        description,
        data,
    })
}
