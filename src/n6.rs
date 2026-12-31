// TRIA Toolbox Codec - N6 Universal Ternary Logical Element & Multi-Beat Ternary Cells
// License: Apache-2.0 (Copyright 2026 DAI0654-TRIA)
//
// Compatible with TRIA-Compute-RS `src/n6.rs` (EDMC 4-feature x 4-trit specification).
// Inputs a, b in {-1, 0, +1}:
//   E(a, b) = +1 if a == b else -1
//   D(a, b) = sign(a - b)
//   M(a, b) = 0 if |a-b|==0, -1 if |a-b|==1, +1 if |a-b|==2
//   C(a, b) = sign(a + b)
// Output:
//   F_w(a, b) = sign(w_E*E + w_D*D + w_M*M + w_C*C), w_j in {-1, 0, +1}
//
// Multi-beat balanced ternary (多拍3値):
//   - 2-beat (`Beat2`): 9 states  [-4..+4]   = 3*t1 + t0
//   - 3-beat (`Beat3`): 27 states [-13..+13] = 9*t2 + 3*t1 + t0
//   Zero (all-Hold) always represents the safe standard fallback state.

/// Ternary value in {-1, 0, +1}.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trit {
    Neg = -1,
    Hold = 0,
    Pos = 1,
}

impl Trit {
    #[inline]
    pub fn as_i8(self) -> i8 {
        self as i8
    }

    #[inline]
    pub fn from_i8(v: i8) -> Self {
        match v.signum() {
            -1 => Trit::Neg,
            1 => Trit::Pos,
            _ => Trit::Hold,
        }
    }
}

/// 2-beat balanced ternary value (`[-4..=+4]`, 9 states): `3 * beats[1] + beats[0]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Beat2 {
    pub beats: [Trit; 2], // [LSB (1x), MSB (3x)]
}

impl Beat2 {
    pub const ZERO: Self = Self {
        beats: [Trit::Hold, Trit::Hold],
    };

    /// Construct from a signed integer clamped to `[-4, +4]`.
    #[inline]
    pub fn from_i8(v: i8) -> Self {
        let mut n = v.clamp(-4, 4);
        let mut b = [Trit::Hold; 2];
        for slot in &mut b {
            let mut r = n % 3;
            n /= 3;
            if r == 2 {
                r = -1;
                n += 1;
            } else if r == -2 {
                r = 1;
                n -= 1;
            }
            *slot = Trit::from_i8(r);
        }
        Self { beats: b }
    }

    /// Decode balanced ternary value in `[-4, +4]`.
    #[inline]
    pub fn value(self) -> i8 {
        self.beats[0].as_i8() + 3 * self.beats[1].as_i8()
    }

    /// Coarse sign trit (`Pos`, `Hold`, `Neg`).
    #[inline]
    pub fn sign_trit(self) -> Trit {
        Trit::from_i8(self.value())
    }
}

/// 3-beat balanced ternary value (`[-13..=+13]`, 27 states): `9 * beats[2] + 3 * beats[1] + beats[0]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Beat3 {
    pub beats: [Trit; 3], // [LSB (1x), MID (3x), MSB (9x)]
}

impl Beat3 {
    pub const ZERO: Self = Self {
        beats: [Trit::Hold, Trit::Hold, Trit::Hold],
    };

    /// Construct from a signed integer clamped to `[-13, +13]`.
    #[inline]
    pub fn from_i8(v: i8) -> Self {
        let mut n = v.clamp(-13, 13);
        let mut b = [Trit::Hold; 3];
        for slot in &mut b {
            let mut r = n % 3;
            n /= 3;
            if r == 2 {
                r = -1;
                n += 1;
            } else if r == -2 {
                r = 1;
                n -= 1;
            }
            *slot = Trit::from_i8(r);
        }
        Self { beats: b }
    }

    /// Construct directly from 3 trits `[msb, mid, lsb]`.
    #[inline]
    pub fn from_trits(msb: Trit, mid: Trit, lsb: Trit) -> Self {
        Self {
            beats: [lsb, mid, msb],
        }
    }

    /// Decode balanced ternary value in `[-13, +13]`.
    #[inline]
    pub fn value(self) -> i8 {
        self.beats[0].as_i8() + 3 * self.beats[1].as_i8() + 9 * self.beats[2].as_i8()
    }

    /// Coarse sign trit (`Pos`, `Hold`, `Neg`).
    #[inline]
    pub fn sign_trit(self) -> Trit {
        Trit::from_i8(self.value())
    }
}

/// Core TRIA N6 EDMC gate evaluation (identical to `TRIA-Compute-RS::n6::n6_eval`).
#[inline]
pub fn n6_eval(w: [i8; 4], a: i8, b: i8) -> i8 {
    let e: i8 = if a == b { 1 } else { -1 };
    let d: i8 = (a - b).signum();
    let m: i8 = match (a - b).abs() {
        0 => 0,
        1 => -1,
        _ => 1,
    };
    let c: i8 = (a + b).signum();
    let s: i8 = w[0] * e + w[1] * d + w[2] * m + w[3] * c;
    s.signum()
}

/// Standard N6 weight presets used by codec decision cells.
/// Consensus gate: F(a, b) = sign(a + b). Conflicting (+1, -1) yields 0 (Hold).
pub const W_CONSENSUS: [i8; 4] = [0, 0, 0, 1];
/// Difference / comparison gate: F(a, b) = sign(a - b).
pub const W_DIFF: [i8; 4] = [0, 1, 0, 0];
/// Equality gate: F(a, b) = +1 if a == b else -1.
pub const W_EQUAL: [i8; 4] = [1, 0, 0, 0];

/// Quantize a signed metric into a Trit with a deadband (uncertain zone -> Hold).
#[inline]
pub fn quantize_trit_f64(val: f64, deadband: f64) -> Trit {
    if val > deadband {
        Trit::Pos
    } else if val < -deadband {
        Trit::Neg
    } else {
        Trit::Hold
    }
}

/// Quantize a signed metric into a 2-beat balanced ternary value (`[-4..+4]`).
/// `step` is the quantization step size; `|val| < 0.5 * step` maps to `Beat2::ZERO` (Hold).
#[inline]
pub fn quantize_beat2_f64(val: f64, step: f64) -> Beat2 {
    if step <= 0.0 || !val.is_finite() {
        return Beat2::ZERO;
    }
    let q = (val / step).round().clamp(-4.0, 4.0) as i8;
    Beat2::from_i8(q)
}

/// Quantize a signed metric into a 3-beat balanced ternary value (`[-13..+13]`).
/// `step` is the quantization step size; `|val| < 0.5 * step` maps to `Beat3::ZERO` (Hold).
#[inline]
pub fn quantize_beat3_f64(val: f64, step: f64) -> Beat3 {
    if step <= 0.0 || !val.is_finite() {
        return Beat3::ZERO;
    }
    let q = (val / step).round().clamp(-13.0, 13.0) as i8;
    Beat3::from_i8(q)
}

/// Combine two 3-beat ternary states via N6 per-beat consensus (conflicting beats resolve to Hold).
#[inline]
pub fn n6_beat3_consensus(a: Beat3, b: Beat3) -> Beat3 {
    Beat3 {
        beats: [
            n6_consensus(a.beats[0], b.beats[0]),
            n6_consensus(a.beats[1], b.beats[1]),
            n6_consensus(a.beats[2], b.beats[2]),
        ],
    }
}

/// Quantize an integer comparison `cand_cost` vs `base_cost` with a margin.
#[inline]
pub fn compare_cost_trit(cand_cost: i64, base_cost: i64, margin: i64) -> Trit {
    let diff = base_cost - cand_cost;
    if diff > margin {
        Trit::Pos
    } else if diff < -margin {
        Trit::Neg
    } else {
        Trit::Hold
    }
}

/// Consensus N6 cell: combines two ternary votes via `W_CONSENSUS`.
#[inline]
pub fn n6_consensus(a: Trit, b: Trit) -> Trit {
    Trit::from_i8(n6_eval(W_CONSENSUS, a.as_i8(), b.as_i8()))
}

/// Strict unanimous N6 cell (2-gate N6 composition).
#[inline]
pub fn n6_strict_consensus(a: Trit, b: Trit) -> Trit {
    let eq = n6_eval(W_EQUAL, a.as_i8(), b.as_i8());
    let c = n6_eval(W_CONSENSUS, a.as_i8(), b.as_i8());
    if eq == 1 {
        Trit::from_i8(c)
    } else {
        Trit::Hold
    }
}

/// Three-input N6 voting cell (cascaded consensus with hold preservation).
#[inline]
pub fn n6_vote3(a: Trit, b: Trit, c: Trit) -> Trit {
    let ab = n6_eval(W_CONSENSUS, a.as_i8(), b.as_i8());
    let bc = n6_eval(W_CONSENSUS, b.as_i8(), c.as_i8());
    Trit::from_i8(n6_eval(W_CONSENSUS, ab, bc))
}

/// Ternary comparison of two ternary states using `W_DIFF`.
#[inline]
pub fn n6_diff(a: Trit, b: Trit) -> Trit {
    Trit::from_i8(n6_eval(W_DIFF, a.as_i8(), b.as_i8()))
}

/// Counters tracking N6 decisions for diagnostics and verification.
#[derive(Debug, Clone, Default)]
pub struct N6Stats {
    pub pos_count: u64,
    pub hold_count: u64,
    pub neg_count: u64,
}

impl N6Stats {
    #[inline]
    pub fn record(&mut self, t: Trit) {
        match t {
            Trit::Pos => self.pos_count += 1,
            Trit::Hold => self.hold_count += 1,
            Trit::Neg => self.neg_count += 1,
        }
    }

    pub fn total(&self) -> u64 {
        self.pos_count + self.hold_count + self.neg_count
    }
}

/// Counters tracking multi-beat balanced ternary decisions (`Beat2` / `Beat3`).
#[derive(Debug, Clone, Default)]
pub struct MultiBeatStats {
    pub pos_count: u64,
    pub hold_count: u64,
    pub neg_count: u64,
    pub sum_abs: u64,
}

impl MultiBeatStats {
    #[inline]
    pub fn record_val(&mut self, v: i8) {
        if v > 0 {
            self.pos_count += 1;
        } else if v < 0 {
            self.neg_count += 1;
        } else {
            self.hold_count += 1;
        }
        self.sum_abs += v.unsigned_abs() as u64;
    }
}

/// Deterministic 6-octave Voss-McCartney balanced ternary 1/f fluctuation generator.
/// Each octave stage holds a balanced ternary trit `{-1, 0, +1}` updated at period `2^stage`,
/// producing smooth 1/f autocorrelation with zero external dependencies and zero `unsafe`.
#[derive(Debug, Clone)]
pub struct TernaryPinkOsc {
    stages: [Trit; 6],
    step: u64,
    rng_state: u64,
}

impl TernaryPinkOsc {
    pub fn new(seed: u64) -> Self {
        let mut osc = Self {
            stages: [Trit::Hold; 6],
            step: 0,
            rng_state: seed ^ 0x9E37_79B9_7F4A_7C15,
        };
        for s in 0..6 {
            osc.stages[s] = osc.next_trit();
        }
        osc
    }

    #[inline]
    fn next_trit(&mut self) -> Trit {
        self.rng_state = self.rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        match (z % 3) as u8 {
            0 => Trit::Neg,
            1 => Trit::Hold,
            _ => Trit::Pos,
        }
    }

    /// Advance one step and return a normalized 1/f value in `[-1.0, +1.0]`.
    #[inline]
    pub fn next_f64(&mut self) -> f64 {
        self.step = self.step.wrapping_add(1);
        let changed = (self.step.trailing_zeros() as usize).min(5);
        self.stages[changed] = self.next_trit();
        let mut sum = 0i32;
        for &t in &self.stages {
            sum += t.as_i8() as i32;
        }
        (sum as f64) / 6.0
    }
}

/// Deterministic uncorrelated white noise sample matched to `TernaryPinkOsc` RMS (std = 1/3),
/// used for fair A/B comparison against 6-octave ternary 1/f fluctuation.
#[inline]
pub fn white_noise_matched(seed: u64, index: u64) -> f64 {
    let mut z = seed.wrapping_add(index.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    // Map to [-1.0, +1.0], then scale by 1/sqrt(3) so std == 1/3 (exact match to TernaryPinkOsc).
    let u = ((z >> 11) as f64) * (1.0 / ((1u64 << 53) as f64));
    (2.0 * u - 1.0) * 0.5773502691896258
}
