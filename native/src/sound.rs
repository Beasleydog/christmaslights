//! The yard's sounds, made from scratch rather than recorded: the wooden tick of the
//! present reel's marker and the celesta chime when it lands. A reel's whole
//! soundtrack is rendered once, off the main thread, as soon as the present is
//! clicked (its ticks fall exactly where that reel crosses each tile), then played in
//! one go by Windows' own player as the board comes up. Nothing runs per frame.

use std::f64::consts::PI;
use std::sync::{Arc, Mutex};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FLAGS, SND_MEMORY, SND_NODEFAULT};

const SR: usize = 32000;
const SRF: f64 = SR as f64;

/// A small, fast random source (the reveal's seed makes every chime a little different).
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        r.next();
        r
    }
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[((self.next() * v.len() as f64) as usize).min(v.len() - 1)]
    }
    fn gauss(&mut self) -> f64 {
        let (u, v) = (self.next().max(1e-12), self.next());
        (-2.0 * u.ln()).sqrt() * (2.0 * PI * v).cos()
    }
}

/// Stereo, left and right.
struct Buf {
    l: Vec<f64>,
    r: Vec<f64>,
}

impl Buf {
    fn new(secs: f64) -> Buf {
        let n = (secs * SRF) as usize;
        Buf { l: vec![0.0; n], r: vec![0.0; n] }
    }
    fn len(&self) -> usize {
        self.l.len()
    }
    /// Mono `x` in at `at` s, panned -1..1 (equal power).
    fn place(&mut self, x: &[f64], at: f64, pan: f64) {
        let i0 = (at * SRF).max(0.0) as usize;
        let a = (pan + 1.0) * PI / 4.0;
        let (gl, gr) = (a.cos(), a.sin());
        for (j, v) in x.iter().enumerate() {
            let i = i0 + j;
            if i >= self.len() {
                break;
            }
            self.l[i] += v * gl;
            self.r[i] += v * gr;
        }
    }
}

// ---- the wooden tick ------------------------------------------------------------------

/// Two-pole ringing at `f`.
fn resonate(x: &[f64], f: f64, q: f64) -> Vec<f64> {
    let r = (-PI * f / (q * SRF)).exp();
    let c = 2.0 * r * (2.0 * PI * f / SRF).cos();
    let (mut y1, mut y2) = (0.0, 0.0);
    x.iter()
        .map(|v| {
            let y = v * (1.0 - r) + c * y1 - r * r * y2;
            y2 = y1;
            y1 = y;
            y
        })
        .collect()
}

/// A dry little knock: a burst of noise ringing a small wooden body, a touch higher
/// or lower each time.
fn wood(rng: &mut Rng) -> Vec<f64> {
    let n = (0.03 * SRF) as usize;
    let noise: Vec<f64> = (0..n).map(|i| rng.range(-1.0, 1.0) * (-(i as f64) / (0.0015 * SRF)).exp()).collect();
    let f = 1900.0 * rng.range(0.97, 1.03);
    let a = resonate(&noise, f, 9.0);
    let b = resonate(&noise, f * 2.7, 7.0);
    let x: Vec<f64> = a.iter().zip(&b).map(|(a, b)| a + 0.35 * b).collect();
    let peak = x.iter().fold(0.0f64, |m, v| m.max(v.abs())).max(1e-9);
    x.iter().map(|v| v / peak).collect()
}

// ---- the celesta ----------------------------------------------------------------------

/// E5: where the celesta's tunes start.
const BASE: f64 = 659.25;
const LAND_PATTERNS: [&[i32]; 6] = [&[0, 4, 7], &[7, 12], &[4, 7, 12], &[0, 7, 12], &[12, 7, 16], &[4, 12]];
const CHORDS: [&[i32]; 3] = [&[0, 4, 7, 12, 16], &[-5, 0, 4, 7, 12], &[0, 7, 12, 16, 19]];

fn hz(semi: i32) -> f64 {
    BASE * 2f64.powf(semi as f64 / 12.0)
}

/// One celesta note, `dur` s: two slightly detuned FM voices whose brightness dies away
/// faster than their ring, so the strike is bright and the tail pure, with a soft
/// hammer.
fn celesta(f: f64, dur: f64, rng: &mut Rng) -> Vec<f64> {
    let n = (dur * SRF) as usize;
    let voices = [(f, 1.0, rng.range(0.0, 2.0 * PI)), (f * 1.0025, 0.55, rng.range(0.0, 2.0 * PI))];
    (0..n)
        .map(|i| {
            let t = i as f64 / SRF;
            let att = if t < 0.003 { 0.5 - 0.5 * (PI * t / 0.003).cos() } else { 1.0 };
            let env = att * (-t / 0.75).exp();
            let idx = 1.3 * (-t / 0.09).exp();
            let mut v = 0.0;
            for &(fc, g, ph) in &voices {
                v += g * (2.0 * PI * fc * t + idx * (2.0 * PI * fc * 3.5 * t).sin() + ph).sin();
            }
            v * env / 1.55
        })
        .collect()
}

/// The tune it lands on: two or three notes going up.
fn landing(b: &mut Buf, rng: &mut Rng, k: i32, amp: f64) {
    let pat = *rng.pick(&LAND_PATTERNS);
    let gap = rng.range(0.1, 0.13);
    for (i, s) in pat.iter().enumerate() {
        let v = amp * (0.8 + 0.2 * i as f64 / (pat.len() - 1).max(1) as f64) * rng.range(0.9, 1.0);
        let at = i as f64 * gap + rng.range(0.0, 0.012);
        let pan = rng.range(-0.35, 0.35);
        let note = celesta(hz(s + k), 1.8, rng);
        b.place(&note.iter().map(|x| x * v).collect::<Vec<_>>(), at, pan);
    }
}

/// A new find's shadow sharpening: an arpeggio climbing softly over a chord that swells
/// up under it, for `dur` s from `at`.
fn build(b: &mut Buf, rng: &mut Rng, k: i32, at: f64, dur: f64) {
    let ch = *rng.pick(&CHORDS);
    let n = 10;
    for i in 0..n {
        let u = (i as f64 / n as f64).powf(0.75);
        let s = ch[i % ch.len()] + 12 * (i / ch.len()) as i32 - 12;
        let v = 0.12 + 0.22 * i as f64 / n as f64;
        let note = celesta(hz(s + k), 1.2, rng);
        b.place(&note.iter().map(|x| x * v).collect::<Vec<_>>(), at + u * (dur - 0.15), (i as f64 / n as f64 - 0.5) * 0.8);
    }
    let len = ((dur + 0.6) * SRF) as usize;
    for (j, s) in ch.iter().take(3).enumerate() {
        let f = hz(s + k - 12);
        let pad: Vec<f64> = (0..len)
            .map(|i| {
                let t = i as f64 / SRF;
                let swell = (t / dur).min(1.0).powi(2) * (-(t - dur).max(0.0) / 0.25).exp();
                let vib = 0.003 * (2.0 * PI * 5.0 * t + j as f64).sin();
                (2.0 * PI * f * t * (1.0 + vib)).sin() * swell * 0.07
            })
            .collect();
        b.place(&pad, at, (j as f64 - 1.0) * 0.5);
    }
}

/// The colour coming in: a full chord strummed upward, a low bell under it, and a
/// few faint twinkles high above.
fn payoff(b: &mut Buf, rng: &mut Rng, k: i32, at: f64) {
    let ch = *rng.pick(&CHORDS);
    for (i, s) in ch.iter().enumerate() {
        let note = celesta(hz(s + k), 1.8, rng);
        let when = at + i as f64 * 0.035 + rng.range(0.0, 0.01);
        b.place(&note.iter().map(|x| x * 0.5).collect::<Vec<_>>(), when, (i as f64 / (ch.len() - 1) as f64 - 0.5) * 0.9);
    }
    let low = celesta(hz(ch[0] + k - 12), 3.0, rng);
    b.place(&low.iter().map(|x| x * 0.35).collect::<Vec<_>>(), at, 0.0);
    for _ in 0..7 {
        let s = *rng.pick(ch) + 24;
        let v = rng.range(0.05, 0.1);
        let note = celesta(hz(s + k), 0.9, rng);
        let when = at + 0.25 + rng.next() * 1.3;
        b.place(&note.iter().map(|x| x * v).collect::<Vec<_>>(), when, rng.range(-0.8, 0.8));
    }
}

// ---- the room -------------------------------------------------------------------------

/// In-place radix-2 FFT (`inverse` scales by 1/n).
fn fft(re: &mut [f64], im: &mut [f64], inverse: bool) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = 2.0 * PI / len as f64 * if inverse { 1.0 } else { -1.0 };
        let (wr, wi) = (ang.cos(), ang.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0, 0.0);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (xr, xi) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - xr;
                im[b] = im[a] - xi;
                re[a] += xr;
                im[a] += xi;
                let t = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = t;
            }
        }
        len <<= 1;
    }
    if inverse {
        for v in re.iter_mut().chain(im.iter_mut()) {
            *v /= n as f64;
        }
    }
}

/// `x` through impulse response `ir`, as long as `x`.
fn convolve(x: &[f64], ir: &[f64]) -> Vec<f64> {
    let n = (x.len() + ir.len()).next_power_of_two();
    let (mut ar, mut ai) = (vec![0.0; n], vec![0.0; n]);
    let (mut br, mut bi) = (vec![0.0; n], vec![0.0; n]);
    ar[..x.len()].copy_from_slice(x);
    br[..ir.len()].copy_from_slice(ir);
    fft(&mut ar, &mut ai, false);
    fft(&mut br, &mut bi, false);
    for i in 0..n {
        let (r, im) = (ar[i] * br[i] - ai[i] * bi[i], ar[i] * bi[i] + ai[i] * br[i]);
        ar[i] = r;
        ai[i] = im;
    }
    fft(&mut ar, &mut ai, true);
    ar.truncate(x.len());
    ar
}

/// One side of a small room: a noise tail that darkens as it dies, after a short gap.
fn room_side(rng: &mut Rng) -> Vec<f64> {
    const DECAY: f64 = 0.55;
    let n = (DECAY * 3.2 * SRF) as usize;
    let tau = DECAY / 6.9 * 2.0;
    // a gentle one-pole low-pass (Butterworth, 3.5 kHz)
    let kk = (PI * 3500.0 / SRF).tan();
    let (b0, a1) = (kk / (1.0 + kk), (kk - 1.0) / (kk + 1.0));
    let pre = (0.014 * SRF) as usize;
    let mut ir = vec![0.0; pre + n];
    let (mut x1, mut y1) = (0.0, 0.0);
    for i in 0..n {
        let x = rng.gauss() * (-(i as f64 / SRF) / tau).exp();
        let y = b0 * x + b0 * x1 - a1 * y1;
        x1 = x;
        y1 = y;
        ir[pre + i] = y;
    }
    let norm = ir.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-9);
    ir.iter().map(|v| v / norm).collect()
}

/// A Butterworth low-pass (two-pole) at `fc`, in place.
fn low_pass(x: &mut [f64], fc: f64) {
    let w = 2.0 * PI * fc / SRF;
    let alpha = w.sin() / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
    let c = w.cos();
    let a0 = 1.0 + alpha;
    let (b0, b1, b2) = ((1.0 - c) / 2.0 / a0, (1.0 - c) / a0, (1.0 - c) / 2.0 / a0);
    let (a1, a2) = (-2.0 * c / a0, (1.0 - alpha) / a0);
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
    for v in x.iter_mut() {
        let y = b0 * *v + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        x2 = x1;
        x1 = *v;
        y2 = y1;
        y1 = y;
        *v = y;
    }
}

/// Soften, put in the room, and set how loud: `level` is how loud its first second
/// rings (a ringing bell sounds much louder than a click with the same peak).
fn finish(b: &mut Buf, rng: &mut Rng, level: f64) {
    const WET: f64 = 0.28;
    low_pass(&mut b.l, 6000.0);
    low_pass(&mut b.r, 6000.0);
    let (irl, irr) = (room_side(rng), room_side(rng));
    let (wl, wr) = (convolve(&b.l, &irl), convolve(&b.r, &irr));
    for i in 0..b.len() {
        b.l[i] = b.l[i] * (1.0 - WET) + wl[i] * WET * 1.6;
        b.r[i] = b.r[i] * (1.0 - WET) + wr[i] * WET * 1.6;
    }
    let head = SR.min(b.len());
    let rms = ((b.l[..head].iter().chain(&b.r[..head]).map(|v| v * v).sum::<f64>()) / (2 * head) as f64).sqrt().max(1e-9);
    let mut g = level / rms;
    let peak = b.l.iter().chain(&b.r).fold(0.0f64, |m, v| m.max(v.abs())) * g;
    if peak > 0.5 {
        g *= 0.5 / peak;
    }
    let n = b.len();
    for i in 0..n {
        let fade = ((n - i) as f64 / (0.4 * SRF)).min(1.0);
        b.l[i] *= g * fade;
        b.r[i] *= g * fade;
    }
}

/// A reel's soundtrack, from the moment the board comes up: a tick at each of
/// `ticks` (s), then the chime at `land` s. A new find's chime holds on, builds for
/// `unblur` s while its shadow sharpens, and breaks into a full chord.
pub fn reel(seed: u32, ticks: &[f32], land: f32, new: bool, unblur: f32) -> Vec<u8> {
    let mut rng = Rng::new(seed as u64 + 1);
    let unblur = unblur as f64;
    let k = *rng.pick(&[-2, -1, 0, 1, 2]);
    let mut cheer = Buf::new(3.2 + if new { unblur } else { 0.0 });
    landing(&mut cheer, &mut rng, k, if new { 0.8 } else { 1.0 });
    if new {
        build(&mut cheer, &mut rng, k, 0.15, unblur);
        payoff(&mut cheer, &mut rng, k, unblur);
    }
    finish(&mut cheer, &mut rng, if new { 0.045 } else { 0.032 });

    let land = land as f64;
    let mut out = Buf::new(land + cheer.len() as f64 / SRF);
    for &t in ticks {
        let tick: Vec<f64> = wood(&mut rng).iter().map(|v| v * 0.30).collect();
        // straight down the middle, as loud in each ear
        out.place(&tick.iter().map(|v| v * std::f64::consts::SQRT_2).collect::<Vec<_>>(), t as f64, 0.0);
    }
    let at = (land * SRF) as usize;
    for i in 0..cheer.len() {
        if at + i < out.len() {
            out.l[at + i] += cheer.l[i];
            out.r[at + i] += cheer.r[i];
        }
    }
    wav(&out)
}

/// 16-bit stereo WAV.
fn wav(b: &Buf) -> Vec<u8> {
    let n = b.len();
    let data = (n * 4) as u32;
    let mut w = Vec::with_capacity(44 + n * 4);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&(SR as u32).to_le_bytes());
    w.extend_from_slice(&(SR as u32 * 4).to_le_bytes());
    w.extend_from_slice(&4u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data.to_le_bytes());
    for i in 0..n {
        for v in [b.l[i], b.r[i]] {
            w.extend_from_slice(&((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
        }
    }
    w
}

// ---- playing --------------------------------------------------------------------------

/// What's playing, and whose: Windows reads it straight from this memory, so it's
/// kept until something else plays or it's stopped.
static PLAYING: Mutex<Option<(u32, Arc<Vec<u8>>)>> = Mutex::new(None);

/// Play `wav` now (cutting off whatever was playing), on behalf of `owner`.
pub fn play(owner: u32, wav: Arc<Vec<u8>>) {
    let Ok(mut cur) = PLAYING.lock() else { return };
    unsafe {
        let _ = PlaySoundW(PCWSTR(wav.as_ptr() as *const u16), HMODULE::default(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
    // the old one is let go only now that Windows has moved on from it
    *cur = Some((owner, wav));
}

/// Stop whatever's playing (sounds were turned off).
pub fn stop_all() {
    let Ok(mut cur) = PLAYING.lock() else { return };
    if cur.is_some() {
        unsafe {
            let _ = PlaySoundW(PCWSTR::null(), HMODULE::default(), SND_FLAGS(0));
        }
        *cur = None;
    }
}

/// Stop the sound, if `owner`'s is the one playing.
pub fn stop(owner: u32) {
    let Ok(mut cur) = PLAYING.lock() else { return };
    if cur.as_ref().is_some_and(|c| c.0 == owner) {
        unsafe {
            let _ = PlaySoundW(PCWSTR::null(), HMODULE::default(), SND_FLAGS(0));
        }
        *cur = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reel_renders_quietly() {
        let ticks: Vec<f32> = (0..30).map(|i| i as f32 * 0.1).collect();
        for new in [false, true] {
            let w = reel(7, &ticks, 4.6, new, 1.25);
            assert_eq!(&w[..4], b"RIFF");
            let samples: Vec<i16> = w[44..].chunks(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
            let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap() as f64 / 32767.0;
            // ticks peak at 0.3; the chime is held at or under 0.5
            assert!(peak > 0.2 && peak <= 0.51, "peak {peak}");
            // and it actually rings after landing
            let at = (4.7 * SRF) as usize * 2;
            assert!(samples[at..at + 2000].iter().any(|s| s.unsigned_abs() > 500));
        }
    }

    #[test]
    fn fft_round_trips() {
        let x: Vec<f64> = (0..64).map(|i| (i as f64 * 0.3).sin()).collect();
        let (mut re, mut im) = (x.clone(), vec![0.0; 64]);
        fft(&mut re, &mut im, false);
        fft(&mut re, &mut im, true);
        assert!(re.iter().zip(&x).all(|(a, b)| (a - b).abs() < 1e-9));
    }
}

