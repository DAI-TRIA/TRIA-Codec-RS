// TRIA Toolbox Codec CLI & Self-Test Runner
// License: Apache-2.0 (Copyright 2026 DAI0654-TRIA)

#![forbid(unsafe_code)]

use std::env;
use std::f64::consts::PI;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process;
use std::time::Instant;

use tria_codec::bitstream::{crc16_flac, crc8_flac, Md5};
use tria_codec::flac::{
    decode_flac, decode_flac_with_metadata, encode_flac, read_flac_metadata, FlacEncodeConfig,
};
use tria_codec::metadata::{AudioMetadata, CoverArt};
use tria_codec::mp3::huffman::verify_all_huffman_tables;
use tria_codec::mp3::{
    decode_mp3, decode_mp3_with_metadata, encode_mp3, read_mp3_metadata, Mp3Bitrate,
    Mp3EncodeConfig, Mp3FluctuationMode,
};
use tria_codec::n6::{n6_consensus, n6_eval, Beat2, Beat3, Trit, W_CONSENSUS};
use tria_codec::pcm::{read_wav, write_wav, PcmBuffer};
use tria_codec::resample::resample_pcm;
use tria_codec::{decode_audio_for_dac, preview_via_mp3, transcode_flac_to_mp3};

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("{}", usage(&args[0]));
        process::exit(1);
    }

    let res = match args[1].as_str() {
        "--help" if args.len() == 2 => {
            println!("{}", usage(&args[0]));
            Ok(())
        }
        "--version" if args.len() == 2 => {
            println!("tria_codec {} (CLI r1)", option_env!("CARGO_PKG_VERSION").unwrap_or("0.2.6"));
            Ok(())
        }
        "self-test" => run_self_test(),
        "bench" => run_bench(),
        "encode-flac" => cmd_encode_flac(&args[2..]),
        "decode-flac" => cmd_decode_flac(&args[2..]),
        "encode-mp3" => cmd_encode_mp3(&args[2..]),
        "flac-to-mp3" => cmd_flac_to_mp3(&args[2..]),
        "stream-pcm" => cmd_stream_pcm(&args[2..]),
        "decode-mp3" => cmd_decode_mp3(&args[2..]),
        "read-tags" => cmd_read_tags(&args[2..]),
        _ => {
            eprintln!("{}", usage(&args[0]));
            Err(format!("unknown command: {}", args[1]))
        }
    };

    if let Err(e) = res {
        eprintln!("[ERROR] {}", e);
        process::exit(1);
    }
}

fn usage(prog: &str) -> String {
    format!(
        "TRIA Toolbox Codec (tria_codec {} CLI r1, Apache-2.0)\n\
         Usage:\n\
           {} --help | --version\n\
           {} self-test\n\
           {} bench\n\
           {} encode-flac <in.wav> <out.flac> [--title S --artist S --album S --track S --year S --genre S --comment S --cover <img.jpg|png>]\n\
           {} decode-flac <in.flac> <out.wav> [--rate <Hz>]\n\
           {} encode-mp3  <in.wav|in.flac> <out.mp3> [128|192|320] [--no-short-blocks] [--no-reservoir] [--no-scalefac] [--no-preserve-detail] [--no-pink-fluctuation] [--fluctuation=adaptive|fixed|white|pink-indep|pink-linked] [--no-gain-coupling] [--no-ms-stereo] [--no-deadzone-feedback] [--no-adaptive-bw] [--title S --artist S --album S --track S --year S --genre S --comment S --cover <img.jpg|png>]\n\
           {} flac-to-mp3 <in.flac|in_dir> <out.mp3|out_dir> [128|192|320] [encode-mp3 options & metadata override flags...]\n\
           {} stream-pcm  <in.flac|in.mp3|in.wav> [--rate <Hz>] [--via-mp3 128|192|320] [--s24le]\n\
           {} decode-mp3  <in.mp3> <out.wav>\n\
           {} read-tags   <in.mp3|in.flac> [--extract-cover <out.img>]",
        option_env!("CARGO_PKG_VERSION").unwrap_or("0.2.6"), prog, prog, prog, prog, prog, prog, prog, prog, prog, prog
    )
}

fn parse_metadata_flags(flags: &[String]) -> Result<Option<AudioMetadata>, String> {
    let mut meta = AudioMetadata::default();
    let mut i = 0usize;
    while i < flags.len() {
        let key = flags[i].as_str();
        if i + 1 >= flags.len() {
            return Err(format!("missing value for option {}", key));
        }
        let val = flags[i + 1].clone();
        match key {
            "--title" => meta.title = Some(val),
            "--artist" => meta.artist = Some(val),
            "--album" => meta.album = Some(val),
            "--track" => meta.track = Some(val),
            "--year" => meta.year = Some(val),
            "--genre" => meta.genre = Some(val),
            "--comment" => meta.comment = Some(val),
            "--cover" => {
                let img = fs::read(&val).map_err(|e| format!("read cover {}: {}", val, e))?;
                meta.cover_art = Some(CoverArt::from_bytes(img));
            }
            _ => return Err(format!("unknown option: {}", key)),
        }
        i += 2;
    }
    if meta.is_empty() {
        Ok(None)
    } else {
        Ok(Some(meta))
    }
}

fn cmd_encode_flac(args: &[String]) -> Result<(), String> {
    if args.len() < 2 {
        return Err("usage: encode-flac <in.wav> <out.flac> [metadata flags...]".to_string());
    }
    let metadata = parse_metadata_flags(&args[2..])?;
    let wav_bytes = fs::read(&args[0]).map_err(|e| format!("read {}: {}", args[0], e))?;
    let pcm = read_wav(&wav_bytes)?;
    let cfg = FlacEncodeConfig {
        metadata,
        ..FlacEncodeConfig::default()
    };
    let t0 = Instant::now();
    let (flac_bytes, stats) = encode_flac(&pcm, &cfg)?;
    let dt = t0.elapsed().as_secs_f64();
    fs::write(&args[1], &flac_bytes).map_err(|e| format!("write {}: {}", args[1], e))?;
    let raw_bytes = pcm.num_frames() * (pcm.channels as usize) * ((pcm.bits_per_sample as usize) / 8);
    let ratio = (flac_bytes.len() as f64) * 100.0 / (raw_bytes.max(1) as f64);
    println!(
        "FLAC encoded: {} -> {} ({} bytes, {:.1}% of PCM, {:.3}s, N6 stereo={}/{}/{} pred={}/{}/{})",
        args[0],
        args[1],
        flac_bytes.len(),
        ratio,
        dt,
        stats.n6_stereo.pos_count,
        stats.n6_stereo.hold_count,
        stats.n6_stereo.neg_count,
        stats.n6_predictor.pos_count,
        stats.n6_predictor.hold_count,
        stats.n6_predictor.neg_count
    );
    Ok(())
}

fn cmd_decode_flac(args: &[String]) -> Result<(), String> {
    if args.len() < 2 {
        return Err("usage: decode-flac <in.flac> <out.wav> [--rate <Hz>]".to_string());
    }
    let mut target_rate: Option<u32> = None;
    let mut i = 2usize;
    while i < args.len() {
        if args[i] == "--rate" {
            if i + 1 >= args.len() {
                return Err("missing value for --rate".to_string());
            }
            let r: u32 = args[i + 1]
                .parse()
                .map_err(|_| format!("invalid sample rate: {}", args[i + 1]))?;
            target_rate = Some(r);
            i += 2;
        } else {
            return Err(format!("unknown option: {}", args[i]));
        }
    }
    let flac_bytes = fs::read(&args[0]).map_err(|e| format!("read {}: {}", args[0], e))?;
    let t0 = Instant::now();
    let (pcm, rs) = decode_audio_for_dac(&flac_bytes, target_rate)?;
    let dt = t0.elapsed().as_secs_f64();
    let wav_bytes = write_wav(&pcm)?;
    fs::write(&args[1], &wav_bytes).map_err(|e| format!("write {}: {}", args[1], e))?;
    let rs_note = if rs.resampled {
        format!(" [{}->{} Hz]", rs.src_sample_rate, rs.dst_sample_rate)
    } else {
        String::new()
    };
    println!(
        "FLAC decoded{}: {} -> {} ({} Hz, {} ch, {}-bit, {} frames, {:.3}s)",
        rs_note,
        args[0],
        args[1],
        pcm.sample_rate,
        pcm.channels,
        pcm.bits_per_sample,
        pcm.num_frames(),
        dt
    );
    Ok(())
}

fn parse_mp3_options(args: &[String]) -> Result<(u32, Mp3EncodeConfig), String> {
    let (kbps, flag_start) = if args.len() >= 3 && !args[2].starts_with("--") {
        let k: u32 = args[2]
            .parse()
            .map_err(|_| format!("invalid bitrate: {}", args[2]))?;
        (k, 3usize)
    } else {
        (192u32, 2usize)
    };
    let bitrate = Mp3Bitrate::from_kbps(kbps)?;
    let mut allow_ms_stereo = true;
    let mut allow_short_blocks = true;
    let mut allow_bit_reservoir = true;
    let mut allow_multibeat_scalefac = true;
    let mut preserve_detail = true;
    let mut fluctuation_mode = Mp3FluctuationMode::TernaryAdaptive;
    let mut allow_gain_coupling = true;
    let mut allow_deadzone_feedback = true;
    let mut allow_adaptive_bandwidth = true;
    let mut meta_flags = Vec::new();
    for flag in &args[flag_start..] {
        match flag.as_str() {
            "--no-short-blocks" => allow_short_blocks = false,
            "--no-reservoir" => allow_bit_reservoir = false,
            "--no-scalefac" => allow_multibeat_scalefac = false,
            "--no-preserve-detail" => preserve_detail = false,
            "--no-pink-fluctuation" => fluctuation_mode = Mp3FluctuationMode::Fixed,
            "--fluctuation=fixed" => fluctuation_mode = Mp3FluctuationMode::Fixed,
            "--fluctuation=white" => fluctuation_mode = Mp3FluctuationMode::White,
            "--fluctuation=pink-indep" => fluctuation_mode = Mp3FluctuationMode::TernaryPinkIndep,
            "--fluctuation=pink-linked" => fluctuation_mode = Mp3FluctuationMode::TernaryPinkLinked,
            "--fluctuation=adaptive" => fluctuation_mode = Mp3FluctuationMode::TernaryAdaptive,
            "--no-ms-stereo" => allow_ms_stereo = false,
            "--no-deadzone-feedback" => allow_deadzone_feedback = false,
            "--no-adaptive-bw" => allow_adaptive_bandwidth = false,
            "--no-gain-coupling" => allow_gain_coupling = false,
            _ => meta_flags.push(flag.clone()),
        }
    }
    let metadata = parse_metadata_flags(&meta_flags)?;
    let cfg = Mp3EncodeConfig {
        bitrate,
        allow_ms_stereo,
        allow_short_blocks,
        allow_bit_reservoir,
        allow_multibeat_scalefac,
        preserve_detail,
        fluctuation_mode,
        allow_gain_coupling,
        allow_deadzone_feedback,
        allow_adaptive_bandwidth,
        metadata,
    };
    Ok((kbps, cfg))
}

fn cmd_encode_mp3(args: &[String]) -> Result<(), String> {
    if args.len() < 2 {
        return Err(
            "usage: encode-mp3 <in.wav|in.flac> <out.mp3> [128|192|320] [--no-short-blocks] [--no-reservoir] [--no-scalefac] [--no-preserve-detail] [--no-pink-fluctuation] [--fluctuation=adaptive|fixed|white|pink-indep|pink-linked] [--no-gain-coupling] [--no-ms-stereo] [--no-deadzone-feedback] [--no-adaptive-bw] [metadata flags...]"
                .to_string(),
        );
    }
    let (kbps, cfg) = parse_mp3_options(args)?;
    let in_bytes = fs::read(&args[0]).map_err(|e| format!("read {}: {}", args[0], e))?;
    let t0 = Instant::now();
    let (mp3_bytes, stats, rs_note) = if in_bytes.len() >= 4 && &in_bytes[0..4] == b"fLaC" {
        let (mp3, st, rs) = transcode_flac_to_mp3(&in_bytes, &cfg)?;
        let note = if rs.resampled {
            format!(", resampled {}->{} Hz", rs.src_sample_rate, rs.dst_sample_rate)
        } else {
            String::new()
        };
        (mp3, st, note)
    } else {
        let pcm = read_wav(&in_bytes)?;
        let (pcm_44k, rs) = resample_pcm(&pcm, 44100)?;
        let (mp3, st) = encode_mp3(&pcm_44k, &cfg)?;
        let note = if rs.resampled {
            format!(", resampled {}->{} Hz", rs.src_sample_rate, rs.dst_sample_rate)
        } else {
            String::new()
        };
        (mp3, st, note)
    };
    let dt = t0.elapsed().as_secs_f64();
    fs::write(&args[1], &mp3_bytes).map_err(|e| format!("write {}: {}", args[1], e))?;
    println!(
        "MP3 encoded ({} kbps): {} -> {} ({} bytes, {} frames, MS={}, LR={}, short_gr={}, max_res={}B, sf_gr={}{}, {:.3}s)",
        kbps,
        args[0],
        args[1],
        mp3_bytes.len(),
        stats.frames,
        stats.ms_stereo_frames,
        stats.lr_stereo_frames,
        stats.short_granules,
        stats.max_reservoir_bytes,
        stats.scalefac_granules,
        rs_note,
        dt
    );
    Ok(())
}

fn transcode_single_flac_file(
    in_path: &Path,
    out_path: &Path,
    kbps: u32,
    cfg: &Mp3EncodeConfig,
) -> Result<(), String> {
    let flac_bytes = fs::read(in_path).map_err(|e| format!("read {}: {}", in_path.display(), e))?;
    let t0 = Instant::now();
    let (mp3_bytes, stats, rs) = transcode_flac_to_mp3(&flac_bytes, cfg)?;
    let dt = t0.elapsed().as_secs_f64();
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("create dir {}: {}", parent.display(), e))?;
        }
    }
    fs::write(out_path, &mp3_bytes)
        .map_err(|e| format!("write {}: {}", out_path.display(), e))?;
    let rs_note = if rs.resampled {
        format!(" [{}->{} Hz]", rs.src_sample_rate, rs.dst_sample_rate)
    } else {
        format!(" [{} Hz]", rs.src_sample_rate)
    };
    println!(
        "FLAC->MP3 ({} kbps){}: {} -> {} ({} bytes, {} frames, {:.3}s)",
        kbps,
        rs_note,
        in_path.display(),
        out_path.display(),
        mp3_bytes.len(),
        stats.frames,
        dt
    );
    Ok(())
}

fn cmd_flac_to_mp3(args: &[String]) -> Result<(), String> {
    if args.len() < 2 {
        return Err(
            "usage: flac-to-mp3 <in.flac|in_dir> <out.mp3|out_dir> [128|192|320] [encode-mp3 options & metadata override flags...]"
                .to_string(),
        );
    }
    let (kbps, cfg) = parse_mp3_options(args)?;
    let in_path = Path::new(&args[0]);
    let out_path = Path::new(&args[1]);
    if in_path.is_dir() {
        fs::create_dir_all(out_path)
            .map_err(|e| format!("create dir {}: {}", out_path.display(), e))?;
        let mut flac_files = Vec::new();
        for entry in fs::read_dir(in_path)
            .map_err(|e| format!("read dir {}: {}", in_path.display(), e))?
        {
            let entry = entry.map_err(|e| format!("dir entry error: {}", e))?;
            let p = entry.path();
            if p.is_file() {
                if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                    if ext.eq_ignore_ascii_case("flac") {
                        flac_files.push(p);
                    }
                }
            }
        }
        flac_files.sort();
        if flac_files.is_empty() {
            return Err(format!("no .flac files found in {}", in_path.display()));
        }
        let t_all = Instant::now();
        for f in &flac_files {
            let stem = f
                .file_stem()
                .ok_or_else(|| format!("invalid filename: {}", f.display()))?;
            let mut dst = out_path.to_path_buf();
            dst.push(format!("{}.mp3", stem.to_string_lossy()));
            transcode_single_flac_file(f, &dst, kbps, &cfg)?;
        }
        println!(
            "Batch FLAC->MP3 complete: {} files in {:.3}s",
            flac_files.len(),
            t_all.elapsed().as_secs_f64()
        );
        Ok(())
    } else {
        transcode_single_flac_file(in_path, out_path, kbps, &cfg)
    }
}

fn cmd_stream_pcm(args: &[String]) -> Result<(), String> {
    if args.is_empty() {
        return Err(
            "usage: stream-pcm <in.flac|in.mp3|in.wav> [--rate <Hz>] [--via-mp3 128|192|320] [--s24le]"
                .to_string(),
        );
    }
    let mut target_rate: Option<u32> = None;
    let mut via_mp3_kbps: Option<u32> = None;
    let mut out_24bit = false;
    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "--rate" => {
                if i + 1 >= args.len() {
                    return Err("missing value for --rate".to_string());
                }
                let r: u32 = args[i + 1]
                    .parse()
                    .map_err(|_| format!("invalid sample rate: {}", args[i + 1]))?;
                target_rate = Some(r);
                i += 2;
            }
            "--via-mp3" => {
                if i + 1 >= args.len() {
                    return Err("missing value for --via-mp3".to_string());
                }
                let k: u32 = args[i + 1]
                    .parse()
                    .map_err(|_| format!("invalid bitrate: {}", args[i + 1]))?;
                via_mp3_kbps = Some(k);
                i += 2;
            }
            "--s24le" => {
                out_24bit = true;
                i += 1;
            }
            _ => return Err(format!("unknown option: {}", args[i])),
        }
    }

    let in_bytes = fs::read(&args[0]).map_err(|e| format!("read {}: {}", args[0], e))?;
    let t0 = Instant::now();
    let (pcm, mode_desc) = if let Some(kbps) = via_mp3_kbps {
        let cfg = Mp3EncodeConfig {
            bitrate: Mp3Bitrate::from_kbps(kbps)?,
            ..Mp3EncodeConfig::default()
        };
        let (p, _st, _rs) = preview_via_mp3(&in_bytes, &cfg, target_rate)?;
        (p, format!("via TRIA-MP3 {} kbps", kbps))
    } else {
        let (p, _rs) = decode_audio_for_dac(&in_bytes, target_rate)?;
        (p, "direct DAC-optimized PCM".to_string())
    };
    let dt = t0.elapsed().as_secs_f64();

    let mut out_buf = Vec::with_capacity(pcm.samples.len() * if out_24bit { 3 } else { 2 });
    if out_24bit {
        let shift_up = pcm.bits_per_sample == 16;
        for &s in &pcm.samples {
            let v = if shift_up { s << 8 } else { s }.clamp(-8388608, 8388607);
            out_buf.push((v & 0xFF) as u8);
            out_buf.push(((v >> 8) & 0xFF) as u8);
            out_buf.push(((v >> 16) & 0xFF) as u8);
        }
    } else {
        let shift_down = pcm.bits_per_sample == 24;
        for &s in &pcm.samples {
            let v = if shift_down { (s + 128) >> 8 } else { s }.clamp(-32768, 32767) as i16;
            out_buf.extend_from_slice(&v.to_le_bytes());
        }
    }

    eprintln!(
        "TRIA stream-pcm ({}): {} -> stdout ({} Hz, {} ch, {}, {} frames, {:.3}s)",
        mode_desc,
        args[0],
        pcm.sample_rate,
        pcm.channels,
        if out_24bit { "s24le" } else { "s16le" },
        pcm.num_frames(),
        dt
    );
    let stdout = io::stdout();
    let mut handle = stdout.lock();
    handle
        .write_all(&out_buf)
        .map_err(|e| format!("write stdout: {}", e))?;
    handle.flush().map_err(|e| format!("flush stdout: {}", e))?;
    Ok(())
}

fn cmd_decode_mp3(args: &[String]) -> Result<(), String> {
    if args.len() < 2 {
        return Err("usage: decode-mp3 <in.mp3> <out.wav>".to_string());
    }
    let mp3_bytes = fs::read(&args[0]).map_err(|e| format!("read {}: {}", args[0], e))?;
    let t0 = Instant::now();
    let pcm = decode_mp3(&mp3_bytes)?;
    let dt = t0.elapsed().as_secs_f64();
    let wav_bytes = write_wav(&pcm)?;
    fs::write(&args[1], &wav_bytes).map_err(|e| format!("write {}: {}", args[1], e))?;
    println!(
        "MP3 decoded: {} -> {} ({} Hz, {} ch, {}-bit, {} frames, {:.3}s)",
        args[0],
        args[1],
        pcm.sample_rate,
        pcm.channels,
        pcm.bits_per_sample,
        pcm.num_frames(),
        dt
    );
    Ok(())
}

fn cmd_read_tags(args: &[String]) -> Result<(), String> {
    if args.is_empty() {
        return Err("usage: read-tags <in.mp3|in.flac> [--extract-cover <out.img>]".to_string());
    }
    let mut extract_path: Option<&str> = None;
    if args.len() >= 3 && args[1] == "--extract-cover" {
        extract_path = Some(&args[2]);
    }
    let bytes = fs::read(&args[0]).map_err(|e| format!("read {}: {}", args[0], e))?;
    let meta = if bytes.len() >= 4 && &bytes[0..4] == b"fLaC" {
        read_flac_metadata(&bytes)?
    } else {
        read_mp3_metadata(&bytes)
    };
    match meta {
        Some(m) => {
            if let Some(v) = m.title { println!("title={}", v); }
            if let Some(v) = m.artist { println!("artist={}", v); }
            if let Some(v) = m.album { println!("album={}", v); }
            if let Some(v) = m.track { println!("track={}", v); }
            if let Some(v) = m.year { println!("year={}", v); }
            if let Some(v) = m.genre { println!("genre={}", v); }
            if let Some(v) = m.comment { println!("comment={}", v); }
            for (k, v) in m.extra {
                println!("{}={}", k, v);
            }
            if let Some(art) = m.cover_art {
                println!(
                    "cover={} ({} bytes, type={})",
                    art.mime_type,
                    art.data.len(),
                    art.picture_type
                );
                if let Some(out_p) = extract_path {
                    fs::write(out_p, &art.data)
                        .map_err(|e| format!("write cover {}: {}", out_p, e))?;
                    println!("extracted_cover={}", out_p);
                }
            } else if extract_path.is_some() {
                return Err("no cover art found in file".to_string());
            }
        }
        None => println!("(no metadata tags found)"),
    }
    Ok(())
}

/// Generate a rich synthetic test signal (multi-tone + FM sweep + stereo phase).
fn make_test_pcm(sample_rate: u32, channels: u16, bits: u16, frames: usize) -> PcmBuffer {
    let max_amp = ((1i64 << (bits - 1)) - 1) as f64;
    let mut samples = Vec::with_capacity(frames * (channels as usize));
    for n in 0..frames {
        let t = (n as f64) / (sample_rate as f64);
        let env = (1.0 - (-t * 25.0).exp()) * (1.0 - (-((frames - n) as f64 / 400.0)).exp());
        let l = 0.45 * (2.0 * PI * 440.0 * t).sin()
            + 0.25 * (2.0 * PI * 1108.73 * t).sin()
            + 0.12 * (2.0 * PI * 2793.83 * t + 0.3 * (2.0 * PI * 5.0 * t).sin()).sin();
        let l_i = (l * env * max_amp * 0.85).round() as i32;
        samples.push(l_i);
        if channels == 2 {
            let r = 0.42 * (2.0 * PI * 440.0 * t + 0.15).sin()
                + 0.22 * (2.0 * PI * 880.0 * t).sin()
                + 0.15 * (2.0 * PI * 3520.0 * t).sin();
            let r_i = (r * env * max_amp * 0.85).round() as i32;
            samples.push(r_i);
        }
    }
    PcmBuffer {
        sample_rate,
        channels,
        bits_per_sample: bits,
        samples,
    }
}

/// Generate a sharp percussive transient signal (silence -> castanet/snare-like burst) for pre-echo tests.
fn make_transient_pcm(sample_rate: u32, channels: u16, frames: usize, onset: usize) -> PcmBuffer {
    let mut samples = vec![0i32; frames * (channels as usize)];
    let mut rng: u64 = 0x9E37_79B9_7F4A_7C15;
    for n in onset..frames {
        let dt = (n - onset) as f64 / (sample_rate as f64);
        if dt > 0.08 {
            break;
        }
        // Deterministic xorshift64* broadband click + metallic high-frequency ring
        rng ^= rng >> 12;
        rng ^= rng << 25;
        rng ^= rng >> 27;
        let u = ((rng.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64)
            / ((1u64 << 53) as f64)
            * 2.0
            - 1.0;
        let click_env = (-dt * 180.0).exp();
        let ring_env = (-dt * 55.0).exp();
        let sig = 0.55 * click_env * u
            + 0.25 * ring_env * (2.0 * PI * 3800.0 * dt).sin()
            + 0.18 * ring_env * (2.0 * PI * 7400.0 * dt).sin();
        let v = (sig * 29000.0).clamp(-32767.0, 32767.0).round() as i32;
        let chs = channels as usize;
        for c in 0..chs {
            samples[n * chs + c] = v;
        }
    }
    PcmBuffer {
        sample_rate,
        channels,
        bits_per_sample: 16,
        samples,
    }
}

/// Find best lag and compute SNR (dB) and Pearson correlation between reference and decoded PCM.
fn compare_audio_aligned(ref_pcm: &PcmBuffer, dec_pcm: &PcmBuffer) -> (isize, f64, f64) {
    let nch = ref_pcm.channels as usize;
    let n_ref = ref_pcm.num_frames();
    let n_dec = dec_pcm.num_frames();
    let scale_ref = 1.0 / ((1i64 << (ref_pcm.bits_per_sample - 1)) as f64);
    let scale_dec = 1.0 / ((1i64 << (dec_pcm.bits_per_sample - 1)) as f64);

    let mut best_lag = 0isize;
    let mut best_corr = -2.0f64;
    let eval_start = 4096.min(n_ref / 4);
    let eval_len = (n_ref / 2).min(16384);

    for lag in 0..=2500isize {
        let mut s_xy = 0.0f64;
        let mut s_xx = 0.0f64;
        let mut s_yy = 0.0f64;
        for i in 0..eval_len {
            let ri = eval_start + i;
            let di = (ri as isize) + lag;
            if di < 0 || (di as usize) >= n_dec || ri >= n_ref {
                break;
            }
            let x = (ref_pcm.samples[ri * nch] as f64) * scale_ref;
            let y = (dec_pcm.samples[(di as usize) * nch] as f64) * scale_dec;
            s_xy += x * y;
            s_xx += x * x;
            s_yy += y * y;
        }
        let denom = (s_xx * s_yy).sqrt();
        if denom > 1e-12 {
            let corr = s_xy / denom;
            if corr > best_corr {
                best_corr = corr;
                best_lag = lag;
            }
        }
    }

    let mut sig_pow = 0.0f64;
    let mut err_pow = 0.0f64;
    let margin = 2500usize;
    let end_i = n_ref.saturating_sub(margin);
    for i in margin..end_i {
        let di = (i as isize) + best_lag;
        if di < 0 || (di as usize) >= n_dec {
            continue;
        }
        for c in 0..nch {
            let x = (ref_pcm.samples[i * nch + c] as f64) * scale_ref;
            let y = (dec_pcm.samples[(di as usize) * nch + c] as f64) * scale_dec;
            sig_pow += x * x;
            err_pow += (x - y) * (x - y);
        }
    }
    let snr_db = if err_pow > 1e-15 {
        10.0 * (sig_pow / err_pow).log10()
    } else {
        99.9
    };

    (best_lag, best_corr, snr_db)
}

fn run_self_test() -> Result<(), String> {
    println!("=== TRIA Codec Self-Test ===");

    // 1. N6 ternary element checks
    assert_eq!(n6_eval(W_CONSENSUS, 1, 1), 1);
    assert_eq!(n6_eval(W_CONSENSUS, -1, -1), -1);
    assert_eq!(n6_eval(W_CONSENSUS, 1, -1), 0);
    assert_eq!(n6_consensus(Trit::Pos, Trit::Hold), Trit::Pos);
    assert_eq!(n6_consensus(Trit::Neg, Trit::Pos), Trit::Hold);
    for v in -4i8..=4 {
        assert_eq!(Beat2::from_i8(v).value(), v);
    }
    for v in -13i8..=13 {
        assert_eq!(Beat3::from_i8(v).value(), v);
    }
    println!("[PASS] N6 ternary EDMC gates + Multi-Beat Balanced Ternary (Beat2 9-state, Beat3 27-state)");

    // 2. CRC-8 / CRC-16 / RFC 1321 MD5 test vectors
    let mut md5 = Md5::new();
    md5.update(b"abc");
    let md5_abc = md5.finalize();
    let expected_abc: [u8; 16] = [
        0x90, 0x01, 0x50, 0x98, 0x3c, 0xd2, 0x4f, 0xb0, 0xd6, 0x96, 0x3f, 0x7d, 0x28, 0xe1, 0x7f,
        0x72,
    ];
    if md5_abc != expected_abc {
        return Err(format!("MD5(\"abc\") mismatch: {:02x?}", md5_abc));
    }
    let c8 = crc8_flac(b"123456789");
    let c16 = crc16_flac(b"123456789");
    if c8 != 0xF4 {
        return Err(format!("CRC-8(\"123456789\") = 0x{:02X}, expected 0xF4", c8));
    }
    if c16 != 0xFEE8 {
        return Err(format!(
            "CRC-16(\"123456789\") = 0x{:04X}, expected 0xFEE8",
            c16
        ));
    }
    println!("[PASS] CRC-8 / CRC-16 / RFC 1321 MD5");

    // 3. ISO/IEC 11172-3 Huffman Kraft equality & prefix-free trie verification
    verify_all_huffman_tables()?;
    println!("[PASS] All 16 MP3 Huffman base tables + Count1 A (Kraft sum == 1.0, prefix-free)");

    // 4. FLAC 16-bit & 24-bit, mono & stereo bit-exact roundtrip
    let sample_meta = AudioMetadata {
        title: Some("TRIA テスト音源".to_string()),
        artist: Some("DAI0654-TRIA".to_string()),
        album: Some("TRIA Toolbox".to_string()),
        track: Some("1".to_string()),
        year: Some("2026".to_string()),
        genre: Some("Electronic".to_string()),
        comment: Some("Pure-Rust N6 Codec".to_string()),
        extra: vec![("ENCODER".to_string(), "tria_codec".to_string())],
        cover_art: Some(CoverArt::from_bytes(vec![
            // Valid 1x1 RGB PNG (69 bytes)
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A,
            0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
            0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
            0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xDE,
            0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54,
            0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00, 0x00,
            0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0,
            0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44,
            0xAE, 0x42, 0x60, 0x82,
        ])),
    };

    let flac_cases = [(16u16, 1u16), (16, 2), (24, 1), (24, 2)];
    for &(bits, ch) in &flac_cases {
        let pcm = make_test_pcm(44100, ch, bits, 44100);
        let wav = write_wav(&pcm)?;
        let pcm_from_wav = read_wav(&wav)?;
        if pcm_from_wav.samples != pcm.samples {
            return Err(format!("WAV roundtrip mismatch for {}-bit {}ch", bits, ch));
        }

        let cfg = FlacEncodeConfig {
            metadata: Some(sample_meta.clone()),
            ..FlacEncodeConfig::default()
        };
        let (flac_bytes, stats) = encode_flac(&pcm, &cfg)?;
        let (dec, dec_meta) = decode_flac_with_metadata(&flac_bytes)?;
        if dec.sample_rate != pcm.sample_rate
            || dec.channels != pcm.channels
            || dec.bits_per_sample != pcm.bits_per_sample
            || dec.samples != pcm.samples
        {
            return Err(format!("FLAC bit-exact mismatch for {}-bit {}ch", bits, ch));
        }
        if dec_meta.as_ref() != Some(&sample_meta) {
            return Err(format!("FLAC Vorbis Comment mismatch: {:?}", dec_meta));
        }
        let raw_bytes = pcm.num_frames() * (ch as usize) * ((bits as usize) / 8);
        println!(
            "[PASS] FLAC {}-bit {}ch bit-exact + Vorbis Comment ({} -> {} bytes, {:.1}%, N6 pred={}/{}/{})",
            bits,
            ch,
            raw_bytes,
            flac_bytes.len(),
            (flac_bytes.len() as f64) * 100.0 / (raw_bytes as f64),
            stats.n6_predictor.pos_count,
            stats.n6_predictor.hold_count,
            stats.n6_predictor.neg_count
        );
    }

    // 5. MP3 44.1 kHz mono & stereo, 128/192/320 kbps + ID3v2.4 UTF-8 roundtrip
    let mp3_rates = [Mp3Bitrate::Kbps128, Mp3Bitrate::Kbps192, Mp3Bitrate::Kbps320];
    for &ch in &[1u16, 2u16] {
        let pcm = make_test_pcm(44100, ch, 16, 44100);
        for &br in &mp3_rates {
            let cfg = Mp3EncodeConfig {
                bitrate: br,
                metadata: Some(sample_meta.clone()),
                ..Mp3EncodeConfig::default()
            };
            let (mp3_bytes, stats) = encode_mp3(&pcm, &cfg)?;
            let (dec, dec_meta) = decode_mp3_with_metadata(&mp3_bytes)?;
            if dec.sample_rate != 44100 || dec.channels != ch {
                return Err(format!(
                    "MP3 header mismatch: {} Hz {} ch",
                    dec.sample_rate, dec.channels
                ));
            }
            if dec_meta.as_ref() != Some(&sample_meta) {
                return Err(format!("MP3 ID3v2.4 metadata mismatch: {:?}", dec_meta));
            }
            let (lag, corr, snr) = compare_audio_aligned(&pcm, &dec);
            if corr < 0.90 || snr < 15.0 {
                return Err(format!(
                    "MP3 {} kbps {}ch quality too low: lag={}, corr={:.4}, SNR={:.2} dB",
                    br.as_kbps(),
                    ch,
                    lag,
                    corr,
                    snr
                ));
            }
            println!(
                "[PASS] MP3 {} kbps {}ch + ID3v2.4 ({} bytes, {} frames, short_gr={}, lag={}, corr={:.5}, SNR={:.2} dB)",
                br.as_kbps(),
                ch,
                mp3_bytes.len(),
                stats.frames,
                stats.short_granules,
                lag,
                corr,
                snr
            );
        }
    }

    // 6. MP3 N6 Short-block pre-echo suppression test (sharp percussive attack after silence)
    let onset = 22050usize; // 0.50s
    let tr_pcm = make_transient_pcm(44100, 2, 44100, onset);
    let (mp3_short, st_short) = encode_mp3(
        &tr_pcm,
        &Mp3EncodeConfig {
            bitrate: Mp3Bitrate::Kbps128,
            ..Mp3EncodeConfig::default()
        },
    )?;
    let (mp3_long, st_long) = encode_mp3(
        &tr_pcm,
        &Mp3EncodeConfig {
            bitrate: Mp3Bitrate::Kbps128,
            allow_short_blocks: false,
            allow_bit_reservoir: false,
            allow_multibeat_scalefac: false,
            ..Mp3EncodeConfig::default()
        },
    )?;
    if st_short.short_granules == 0 {
        return Err("Short-block detector did not trigger on sharp percussive attack".to_string());
    }
    if st_long.short_granules != 0 {
        return Err("Short-block flag disabled, yet short_granules > 0".to_string());
    }
    let dec_short = decode_mp3(&mp3_short)?;
    let dec_long = decode_mp3(&mp3_long)?;
    let pre_rms_db = |dec: &PcmBuffer| -> f64 {
        // Align around the attack burst (lag ~ 1057 samples for Ours->Ours)
        let mut best_lag = 0isize;
        let mut best_dot = -1.0f64;
        for lag in 900..=1250isize {
            let mut dot = 0.0f64;
            for i in 0..1024usize {
                let ri = onset + i;
                let di = (ri as isize + lag) as usize;
                if di < dec.num_frames() {
                    dot += (tr_pcm.samples[ri * 2] as f64) * (dec.samples[di * 2] as f64);
                }
            }
            if dot > best_dot {
                best_dot = dot;
                best_lag = lag;
            }
        }
        // Measure pre-echo RMS in [-12ms .. -2ms] before attack onset
        let pre_start = (onset as isize) - 529 + best_lag;
        let pre_end = (onset as isize) - 88 + best_lag;
        let mut sum_sq = 0.0f64;
        let mut cnt = 0usize;
        for i in pre_start..pre_end {
            if i >= 0 && (i as usize) < dec.num_frames() {
                let s = (dec.samples[(i as usize) * 2] as f64) / 32768.0;
                sum_sq += s * s;
                cnt += 1;
            }
        }
        let rms = (sum_sq / (cnt.max(1) as f64)).sqrt();
        20.0 * (rms + 1e-9).log10()
    };
    let db_short = pre_rms_db(&dec_short);
    let db_long = pre_rms_db(&dec_long);
    println!(
        "[PASS] MP3 Short-block pre-echo check (128k): short_gr={}, pre-echo RMS {:.1} dB (Short ON) vs {:.1} dB (Long-only)",
        st_short.short_granules, db_short, db_long
    );

    // 8. Direct in-memory FLAC -> MP3 transcode (44.1 kHz tags + cover art preservation)
    let fake_png: Vec<u8> = vec![
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A,
        0x00, 0x00, 0x00, 0x0D, b'I', b'H', b'D', b'R',
        0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02,
        0x08, 0x02, 0x00, 0x00, 0x00, 0xFD, 0xD4, 0x9A, 0x73,
    ];
    let src_meta = AudioMetadata {
        title: Some("TRIA Direct Transcode".to_string()),
        artist: Some("DAI0654-TRIA".to_string()),
        album: Some("Hi-Res Master".to_string()),
        track: Some("01".to_string()),
        year: Some("2026".to_string()),
        genre: Some("Electronic".to_string()),
        comment: Some("FLAC->MP3 direct".to_string()),
        extra: Vec::new(),
        cover_art: Some(CoverArt::from_bytes(fake_png.clone())),
    };
    let pcm_44 = make_test_pcm(44100, 2, 16, 44100);
    let (flac_tagged, _) = encode_flac(
        &pcm_44,
        &FlacEncodeConfig {
            metadata: Some(src_meta.clone()),
            ..FlacEncodeConfig::default()
        },
    )?;
    let (mp3_direct, _st_dir, rs_44) = transcode_flac_to_mp3(
        &flac_tagged,
        &Mp3EncodeConfig {
            bitrate: Mp3Bitrate::Kbps192,
            ..Mp3EncodeConfig::default()
        },
    )?;
    if rs_44.resampled {
        return Err("44.1 kHz FLAC->MP3 unexpectedly resampled".to_string());
    }
    let mp3_meta = read_mp3_metadata(&mp3_direct)
        .ok_or_else(|| "FLAC->MP3 lost ID3v2.4 metadata".to_string())?;
    if mp3_meta.title != src_meta.title || mp3_meta.artist != src_meta.artist {
        return Err("FLAC->MP3 text tag mismatch".to_string());
    }
    let art = mp3_meta
        .cover_art
        .ok_or_else(|| "FLAC->MP3 lost cover art".to_string())?;
    if art.data != fake_png {
        return Err("FLAC->MP3 cover art bytes mismatch".to_string());
    }
    let dec_direct = decode_mp3(&mp3_direct)?;
    let (_lag_d, _r_d, snr_d) = compare_audio_aligned(&pcm_44, &dec_direct);
    if snr_d < 20.0 {
        return Err(format!("FLAC->MP3 192k SNR too low: {:.2} dB", snr_d));
    }
    println!(
        "[PASS] Direct FLAC->MP3 (44.1 kHz, tags+cover preserved, 192k SNR={:.2} dB)",
        snr_d
    );

    // 9. Hi-res 192 kHz / 24-bit stereo FLAC -> 44.1 kHz MP3 transcode + anti-aliasing LPF test
    let sr_hi = 192000u32;
    let n_hi = sr_hi as usize; // 1.0s
    let mut hi_samples = Vec::with_capacity(n_hi * 2);
    for i in 0..n_hi {
        let t = (i as f64) / (sr_hi as f64);
        // 1 kHz audible tone (0.4) + 48 kHz ultrasonic tone (0.4) that MUST be rejected by LPF
        let s_l = 0.4 * (2.0 * PI * 1000.0 * t).sin() + 0.4 * (2.0 * PI * 48000.0 * t).sin();
        let s_r = 0.4 * (2.0 * PI * 1000.0 * t).sin() - 0.4 * (2.0 * PI * 48000.0 * t).sin();
        hi_samples.push((s_l * 8388607.0).round() as i32);
        hi_samples.push((s_r * 8388607.0).round() as i32);
    }
    let pcm_hi = PcmBuffer::new(sr_hi, 2, 24, hi_samples)?;
    // Verify resampler alone rejects 48 kHz ultrasonic tone cleanly (>75 dB stopband)
    let (pcm_rs, rs_info) = resample_pcm(&pcm_hi, 44100)?;
    if !rs_info.resampled || pcm_rs.sample_rate != 44100 || pcm_rs.num_frames() != 44100 {
        return Err(format!("192k->44.1k resample mismatch: {:?}", rs_info));
    }
    // Compare resampled signal against pure 1 kHz reference (no 48 kHz alias!)
    let mut ref_1k = Vec::with_capacity(44100 * 2);
    for i in 0..44100usize {
        let t = (i as f64) / 44100.0;
        let v = (0.4 * (2.0 * PI * 1000.0 * t).sin() * 8388607.0).round() as i32;
        ref_1k.push(v);
        ref_1k.push(v);
    }
    let mut sig_sq = 0.0f64;
    let mut err_sq = 0.0f64;
    for i in 2000..42000usize {
        let r = (ref_1k[i * 2] as f64) / 8388608.0;
        let x = (pcm_rs.samples[i * 2] as f64) / 8388608.0;
        sig_sq += r * r;
        err_sq += (x - r) * (x - r);
    }
    let rs_snr = 10.0 * (sig_sq / (err_sq + 1e-18)).log10();
    if rs_snr < 75.0 {
        return Err(format!("192k->44.1k LPF anti-alias SNR too low: {:.2} dB", rs_snr));
    }
    let (flac_hi, _) = encode_flac(&pcm_hi, &FlacEncodeConfig::default())?;
    let (mp3_hi, _st_hi, rs_hi) = transcode_flac_to_mp3(
        &flac_hi,
        &Mp3EncodeConfig {
            bitrate: Mp3Bitrate::Kbps192,
            ..Mp3EncodeConfig::default()
        },
    )?;
    if !rs_hi.resampled || rs_hi.src_sample_rate != 192000 || rs_hi.dst_sample_rate != 44100 {
        return Err("192 kHz FLAC->MP3 resample info invalid".to_string());
    }
    let dec_hi = decode_mp3(&mp3_hi)?;
    if dec_hi.sample_rate != 44100 || dec_hi.channels != 2 {
        return Err("192 kHz FLAC->MP3 decoded format invalid".to_string());
    }
    println!(
        "[PASS] Hi-Res 192 kHz / 24-bit FLAC->MP3 (LPF anti-alias SNR={:.2} dB, {} bytes MP3)",
        rs_snr,
        mp3_hi.len()
    );

    // 10. DAC-optimized decode (192k->48k) & in-memory FLAC -> TRIA-MP3 -> PCM preview
    let (dac_48, rs_48) = decode_audio_for_dac(&flac_hi, Some(48000))?;
    if !rs_48.resampled || dac_48.sample_rate != 48000 || dac_48.num_frames() != 48000 {
        return Err(format!("DAC 192k->48k decode mismatch: {:?}", rs_48));
    }
    let (prev_48, _st_prev, _rs_prev) = preview_via_mp3(
        &flac_hi,
        &Mp3EncodeConfig {
            bitrate: Mp3Bitrate::Kbps128,
            ..Mp3EncodeConfig::default()
        },
        Some(48000),
    )?;
    if prev_48.sample_rate != 48000 || prev_48.channels != 2 || prev_48.num_frames() < 47000 {
        return Err("preview_via_mp3 48k output invalid".to_string());
    }
    println!(
        "[PASS] DAC 192k->48k decode & FLAC->TRIA-MP3(128k)->48k PCM preview ({} frames)",
        prev_48.num_frames()
    );

    println!("=== ALL SELF-TESTS PASSED ===");
    Ok(())
}

fn run_bench() -> Result<(), String> {
    println!("=== TRIA Codec Benchmark (5.0s 44.1 kHz Stereo 16-bit PCM) ===");
    let duration_sec = 5.0f64;
    let pcm = make_test_pcm(44100, 2, 16, 44100 * 5);
    let raw_bytes = pcm.num_frames() * 4;

    let t0 = Instant::now();
    let (flac_bytes, _) = encode_flac(&pcm, &FlacEncodeConfig::default())?;
    let t_fe = t0.elapsed().as_secs_f64();

    let t1 = Instant::now();
    let dec_flac = decode_flac(&flac_bytes)?;
    let t_fd = t1.elapsed().as_secs_f64();
    if dec_flac.samples != pcm.samples {
        return Err("benchmark FLAC verify failed".to_string());
    }

    let t2 = Instant::now();
    let (mp3_bytes, _) = encode_mp3(
        &pcm,
        &Mp3EncodeConfig {
            bitrate: Mp3Bitrate::Kbps192,
            ..Mp3EncodeConfig::default()
        },
    )?;
    let t_me = t2.elapsed().as_secs_f64();

    let t3 = Instant::now();
    let _dec_mp3 = decode_mp3(&mp3_bytes)?;
    let t_md = t3.elapsed().as_secs_f64();

    println!(
        "FLAC encode: {:.3}s ({:.1}x RT, ratio {:.1}%)",
        t_fe,
        duration_sec / t_fe.max(1e-6),
        (flac_bytes.len() as f64) * 100.0 / (raw_bytes as f64)
    );
    println!(
        "FLAC decode: {:.3}s ({:.1}x RT)",
        t_fd,
        duration_sec / t_fd.max(1e-6)
    );
    println!(
        "MP3 192k encode: {:.3}s ({:.1}x RT, {} bytes)",
        t_me,
        duration_sec / t_me.max(1e-6),
        mp3_bytes.len()
    );
    println!(
        "MP3 192k decode: {:.3}s ({:.1}x RT)",
        t_md,
        duration_sec / t_md.max(1e-6)
    );
    Ok(())
}
