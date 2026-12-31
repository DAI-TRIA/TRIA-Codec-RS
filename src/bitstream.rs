// TRIA Toolbox Codec - Bitstream Reader/Writer, CRC-8, CRC-16, and RFC 1321 MD5
// License: Apache-2.0 (Copyright 2026 DAI0654-TRIA)

/// MSB-first bit writer used by both FLAC and MP3 encoders.
#[derive(Debug, Clone, Default)]
pub struct BitWriter {
    buf: Vec<u8>,
    cur_byte: u8,
    bit_count: u8, // bits currently buffered in cur_byte (0..8)
}

impl BitWriter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(bytes: usize) -> Self {
        Self {
            buf: Vec::with_capacity(bytes),
            cur_byte: 0,
            bit_count: 0,
        }
    }

    /// Write `n` lowest bits of `val` MSB-first (`0 <= n <= 64`).
    #[inline]
    pub fn write_bits(&mut self, val: u64, n: u32) {
        if n == 0 {
            return;
        }
        let mut remaining = n;
        while remaining > 0 {
            let space = 8 - (self.bit_count as u32);
            if remaining >= space {
                let shift = remaining - space;
                let mask = if space == 8 { 0xFFu64 } else { (1u64 << space) - 1 };
                let bits = ((val >> shift) & mask) as u8;
                self.cur_byte |= bits;
                self.buf.push(self.cur_byte);
                self.cur_byte = 0;
                self.bit_count = 0;
                remaining -= space;
            } else {
                let mask = (1u64 << remaining) - 1;
                let bits = (val & mask) as u8;
                let shift = space - remaining;
                self.cur_byte |= bits << shift;
                self.bit_count += remaining as u8;
                remaining = 0;
            }
        }
    }

    /// Write a signed `n`-bit two's complement integer (`1 <= n <= 64`).
    #[inline]
    pub fn write_signed(&mut self, val: i64, n: u32) {
        let mask = if n == 64 { u64::MAX } else { (1u64 << n) - 1 };
        self.write_bits((val as u64) & mask, n);
    }

    /// Write `q` zero bits followed by a single `1` bit (FLAC unary coding).
    #[inline]
    pub fn write_unary(&mut self, mut q: u32) {
        while q >= 32 {
            self.write_bits(0, 32);
            q -= 32;
        }
        if q > 0 {
            self.write_bits(0, q);
        }
        self.write_bits(1, 1);
    }

    /// Pad with zero bits to the next byte boundary.
    pub fn align_to_byte(&mut self) {
        if self.bit_count > 0 {
            self.buf.push(self.cur_byte);
            self.cur_byte = 0;
            self.bit_count = 0;
        }
    }

    /// Append raw bytes (must be byte-aligned or will align first).
    pub fn write_bytes(&mut self, data: &[u8]) {
        self.align_to_byte();
        self.buf.extend_from_slice(data);
    }

    pub fn total_bits(&self) -> usize {
        self.buf.len() * 8 + (self.bit_count as usize)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.buf
    }

    pub fn into_bytes(mut self) -> Vec<u8> {
        self.align_to_byte();
        self.buf
    }
}

/// MSB-first bit reader over a byte slice.
#[derive(Debug, Clone)]
pub struct BitReader<'a> {
    data: &'a [u8],
    bit_pos: usize,
}

impl<'a> BitReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, bit_pos: 0 }
    }

    pub fn bit_pos(&self) -> usize {
        self.bit_pos
    }

    pub fn byte_pos(&self) -> usize {
        self.bit_pos / 8
    }

    pub fn bits_remaining(&self) -> usize {
        (self.data.len() * 8).saturating_sub(self.bit_pos)
    }

    pub fn seek_bit(&mut self, pos: usize) {
        self.bit_pos = pos;
    }

    pub fn align_to_byte(&mut self) {
        let rem = self.bit_pos & 7;
        if rem != 0 {
            self.bit_pos += 8 - rem;
        }
    }

    #[inline]
    pub fn read_bit(&mut self) -> Result<u32, String> {
        let byte_idx = self.bit_pos >> 3;
        if byte_idx >= self.data.len() {
            return Err("unexpected end of bitstream".to_string());
        }
        let bit_idx = 7 - (self.bit_pos & 7);
        self.bit_pos += 1;
        Ok(((self.data[byte_idx] >> bit_idx) & 1) as u32)
    }

    #[inline]
    pub fn read_bits(&mut self, n: u32) -> Result<u64, String> {
        if n == 0 {
            return Ok(0);
        }
        if n > 64 {
            return Err("cannot read more than 64 bits at once".to_string());
        }
        if self.bits_remaining() < n as usize {
            return Err("unexpected end of bitstream".to_string());
        }
        let mut out = 0u64;
        let mut rem = n as usize;
        while rem > 0 {
            let byte_idx = self.bit_pos >> 3;
            let bit_off = self.bit_pos & 7;
            let avail = 8 - bit_off;
            let take = rem.min(avail);
            let shift = avail - take;
            let mask = if take == 8 { 0xFFu8 } else { ((1u16 << take) - 1) as u8 };
            let bits = (self.data[byte_idx] >> shift) & mask;
            out = (out << take) | (bits as u64);
            self.bit_pos += take;
            rem -= take;
        }
        Ok(out)
    }

    #[inline]
    pub fn read_signed(&mut self, n: u32) -> Result<i64, String> {
        if n == 0 {
            return Ok(0);
        }
        let raw = self.read_bits(n)?;
        if n == 64 {
            Ok(raw as i64)
        } else {
            let sign_bit = 1u64 << (n - 1);
            if (raw & sign_bit) != 0 {
                Ok((raw | (!0u64 << n)) as i64)
            } else {
                Ok(raw as i64)
            }
        }
    }

    /// Count zero bits until the next `1` bit (FLAC unary).
    #[inline]
    pub fn read_unary(&mut self) -> Result<u32, String> {
        let mut count = 0u32;
        loop {
            if self.read_bit()? == 1 {
                return Ok(count);
            }
            count += 1;
            if count > 1_000_000 {
                return Err("runaway unary code in bitstream".to_string());
            }
        }
    }
}

/// FLAC CRC-8 (polynomial x^8 + x^2 + x + 1 => 0x07).
pub fn crc8_flac(data: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &b in data {
        crc ^= b;
        for _ in 0..8 {
            if (crc & 0x80) != 0 {
                crc = (crc << 1) ^ 0x07;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// FLAC CRC-16 (polynomial x^16 + x^15 + x^2 + 1 => 0x8005).
pub fn crc16_flac(data: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ 0x8005;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// Pure-Rust RFC 1321 MD5 hasher for FLAC STREAMINFO integrity verification.
pub struct Md5 {
    state: [u32; 4],
    count: u64, // total bytes processed
    buf: [u8; 64],
    buf_len: usize,
}

impl Md5 {
    pub fn new() -> Self {
        Self {
            state: [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476],
            count: 0,
            buf: [0u8; 64],
            buf_len: 0,
        }
    }

    pub fn update(&mut self, mut input: &[u8]) {
        self.count += input.len() as u64;
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(input.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&input[..take]);
            self.buf_len += take;
            input = &input[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while input.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&input[..64]);
            self.compress(&block);
            input = &input[64..];
        }
        if !input.is_empty() {
            self.buf[..input.len()].copy_from_slice(input);
            self.buf_len = input.len();
        }
    }

    pub fn finalize(mut self) -> [u8; 16] {
        let bit_len = self.count.wrapping_mul(8);
        let mut pad = [0u8; 72];
        pad[0] = 0x80;
        let pad_len = if self.buf_len < 56 {
            56 - self.buf_len
        } else {
            120 - self.buf_len
        };
        self.update(&pad[..pad_len]);
        self.update(&bit_len.to_le_bytes());
        let mut out = [0u8; 16];
        for i in 0..4 {
            out[i * 4..(i + 1) * 4].copy_from_slice(&self.state[i].to_le_bytes());
        }
        out
    }

    fn compress(&mut self, block: &[u8; 64]) {
        const S: [u32; 64] = [
            7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
            5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
            4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
            6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
        ];
        const K: [u32; 64] = [
            0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
            0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
            0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
            0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
            0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
            0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
            0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
            0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
        ];
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        let mut a = self.state[0];
        let mut b = self.state[1];
        let mut c = self.state[2];
        let mut d = self.state[3];

        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = temp;
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
    }
}

/// Compute FLAC STREAMINFO MD5 of signed interleaved PCM samples.
pub fn flac_pcm_md5(samples: &[i32], bits_per_sample: u16) -> [u8; 16] {
    let mut md5 = Md5::new();
    match bits_per_sample {
        16 => {
            for &s in samples {
                let v = s as i16;
                let buf = v.to_le_bytes();
                md5.update(&buf);
            }
        }
        24 => {
            let mut buf = [0u8; 3];
            for &s in samples {
                buf[0] = (s & 0xFF) as u8;
                buf[1] = ((s >> 8) & 0xFF) as u8;
                buf[2] = ((s >> 16) & 0xFF) as u8;
                md5.update(&buf);
            }
        }
        _ => {}
    }
    md5.finalize()
}
