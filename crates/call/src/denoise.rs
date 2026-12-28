//! Strong noise suppression: DeepFilterNet 3 (libDF, run with tract), at
//! 48 kHz in 10 ms frames, on this device's microphone before it is sent.
//!
//! Run as DeepFilterNet ships it (its thresholds, 35 dB for both stages, which the old 20 dB deep-filter cut-off had
//! turned off in loud speech), with a light smoothing on top (#1028): no frame goes down more than the attenuation limit
//! (40 dB); a frame clearly louder than the noise floor (what the model itself took down, not the quietest frame) keeps
//! at least part of itself ([`SPEECH_OVER`], the floor margin); and the gain falls at most 2 dB per frame, so a voice
//! trailing off fades instead of chopping. What is kept beyond the model's output is mixed back from the frame as it came
//! in. The benchmark (scripts/ns-bench) measured the old tuning against this: DNSMOS OVRL 2.92 to 3.16, BAK 3.72 to 4.00.

/// How late the cleaned voice comes out, in samples (30 ms).
#[allow(dead_code)]
pub const DELAY: usize = crate::noise::DFN_DELAY;

use crate::noise::NoiseTuning;

/// A frame with more than this times the noise floor's energy is speech...
const SPEECH_OVER: f32 = 8.0;
// ...and keeps at least `tuning.floor_margin_db` (-3 dB by default) of what
// is above it (`(1 - SPEECH_OVER * floor / energy).sqrt()`).
/// How fast the noise floor (the quietest frame lately) rises: 3 dB/s.
const FLOOR_RISE_DB: f32 = 0.03;

/// The model is sure a frame is not speech when its local SNR estimate (floored at -15 dB) is under [`QUIET_LSNR`] for
/// [`QUIET_FRAMES`] frames in a row (#1028). Then the attenuation limit is [`QUIET_ATTEN_DB`], and neither the floor margin
/// nor the 2 dB fall limit applies: the gain falls [`QUIET_FALL_DB`] per frame. Two frames at or above [`QUIET_EXIT_LSNR`], or
/// one at or above [`QUIET_EXIT_NOW`], end it, for the frame itself too (so a voice's first frame keeps its floor margin).
/// The benchmark (mean of 32 mixes): noise-only clips -26.5 dB to -49.3 dB, DNSMOS within 0.02, dropouts 4.1% to 4.26%
/// (an entry at -3 dB cost 4.36%: speech the model rates low, in traffic and babble, fell with the noise).
const QUIET_LSNR: f32 = -12.0;
const QUIET_FRAMES: usize = 3;
const QUIET_EXIT: usize = 2;
const QUIET_EXIT_LSNR: f32 = -3.0;
const QUIET_EXIT_NOW: f32 = 0.0;
const QUIET_ATTEN_DB: f32 = 90.0;
const QUIET_FALL_DB: f32 = 40.0;

/// 10 ms at 48 kHz.
pub const FRAME: usize = 480;

/// After frames it missed, the model's next [`DELAY`] of output is of the
/// frames before them (its look-ahead): not used.
pub struct Denoiser {
    model: df::tract::DfTract,
    /// Which model it is (the low-delay one only when its file was there).
    kind: crate::noise::NoiseModel,
    /// How late its output comes, in samples.
    delay: usize,
    input: ndarray::Array2<f32>,
    output: ndarray::Array2<f32>,
    /// The frames that went in, [`DELAY`] long: the one the output matches
    /// is the oldest.
    history: std::collections::VecDeque<f32>,
    /// What the model and the smoothing are tuned to now.
    tuning: NoiseTuning,
    /// The last frame's gain (amplitude, as sent).
    gain: f32,
    /// The noise floor: the quietest frame energy lately (rises 3 dB/s).
    noise: f32,
    /// Frames the model has cleaned in a row (since [`Denoiser::pass`]).
    run: usize,
    /// The noise energy per frame as the model itself judges it: a slow average of the frames it took down by 12 dB or more
    /// (0 until there is one). Better than the quietest frame, which keys, babble and a kitchen put far under their usual level.
    confirmed: f32,
    /// The model as DeepFilterNet ships it, without our limits and smoothing (the benchmark's reference, #1028).
    raw: bool,
    /// Frames in a row the model has called non-speech (local SNR under a threshold).
    quiet_run: usize,
    /// Frames in a row the model has called speech again (counted while quiet).
    loud_run: usize,
    /// The quiet state: entered after [`QUIET_FRAMES`] non-speech frames, left after [`QUIET_EXIT`] speech ones.
    quiet_on: bool,
    /// Onset guard (#1066): frames left in which a voiced rise over the quietest floor keeps what is above it.
    guard: usize,
    /// Noise level while the model is sure nothing is spoken (frames the guard let through do not count).
    qref: f32,
    gp: GuardParams,
}

/// Experiment parameters (env GUARD_*), to be fixed constants once measured.
#[derive(Clone, Copy)]
struct GuardParams {
    on: bool,
    ratio: f32,
    over: f32,
    hold: usize,
    pitch: f32,
    look: bool,
    quiet_off: bool,
    refc: u8,
    need: usize,
    crest: f32,
    cap: f32,
    armed: bool,
    trace: bool,
}

impl GuardParams {
    fn from_env() -> Self {
        let f = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(d);
        Self {
            on: f("GUARD_ON", 0.0) > 0.0,
            ratio: 10f32.powf(f("GUARD_RATIO_DB", 6.0) / 10.0),
            over: 10f32.powf(f("GUARD_OVER_DB", 6.0) / 10.0),
            hold: f("GUARD_HOLD", 25.0) as usize,
            pitch: f("GUARD_PITCH", 0.5),
            look: f("GUARD_LOOK", 1.0) > 0.0,
            quiet_off: f("GUARD_QUIET_OFF", 1.0) > 0.0,
            refc: f("GUARD_REF", 0.0) as u8,
            need: f("GUARD_NEED", 1.0) as usize,
            crest: f("GUARD_CREST", 0.0),
            cap: 10f32.powf(f("GUARD_CAP_DB", 6.0) / 10.0),
            armed: f("GUARD_ARMED", 0.0) > 0.0,
            trace: f("GUARD_TRACE", 0.0) > 0.0,
        }
    }
}

/// Normalised autocorrelation peak (80-400 Hz) of `x` (48 kHz), on a 4x decimated copy.
fn voicing(x: &[f32]) -> f32 {
    let d: Vec<f32> = x.chunks_exact(4).map(|c| c.iter().sum::<f32>() * 0.25).collect();
    let mut best = 0.0f32;
    for lag in 30..=150usize {
        if lag + 60 >= d.len() {
            break;
        }
        let (mut xy, mut xx, mut yy) = (0.0f32, 0.0f32, 0.0f32);
        for i in lag..d.len() {
            xy += d[i] * d[i - lag];
            xx += d[i] * d[i];
            yy += d[i - lag] * d[i - lag];
        }
        let n = (xx * yy).sqrt();
        if n > 1e-12 {
            best = best.max(xy / n);
        }
    }
    best
}

impl Denoiser {
    /// Loads the model the tuning names: DeepFilterNet 3, built in, or the
    /// low-delay one from its downloaded file (checked against the pinned
    /// hash); where that is not there the built-in one runs (about 0.2 s).
    pub fn new(tuning: &NoiseTuning) -> Result<Self, String> {
        use crate::noise::NoiseModel;
        let (kind, params) = match tuning.model {
            NoiseModel::DeepFilterNet3LowDelay => {
                let loaded = crate::noise_model::low_delay_path()
                    .ok_or_else(|| "no place for downloaded models".to_owned())
                    .and_then(|path| crate::noise_model::read_low_delay(&path))
                    .and_then(|bytes| {
                        df::tract::DfParams::from_bytes(&bytes).map_err(|err| format!("{err:#}"))
                    });
                match loaded {
                    Ok(params) => (NoiseModel::DeepFilterNet3LowDelay, params),
                    Err(why) => {
                        tracing::warn!(%why, "low-delay noise model not used; DeepFilterNet 3 runs");
                        (NoiseModel::DeepFilterNet3, df::tract::DfParams::default())
                    }
                }
            }
            NoiseModel::DeepFilterNet3 => (NoiseModel::DeepFilterNet3, df::tract::DfParams::default()),
        };
        let delay = kind.delay();
        let runtime = df::tract::RuntimeParams::default_with_ch(1);
        let model = df::tract::DfTract::new(params, &runtime).map_err(|err| format!("{err:#}"))?;
        if model.hop_size != FRAME || model.sr != 48_000 {
            return Err(format!(
                "the model works in {} samples at {} Hz",
                model.hop_size, model.sr
            ));
        }
        let mut denoiser = Self {
            model,
            kind,
            delay,
            input: ndarray::Array2::zeros((1, FRAME)),
            output: ndarray::Array2::zeros((1, FRAME)),
            history: std::iter::repeat_n(0.0, delay).collect(),
            gain: 1.0,
            noise: 0.0,
            run: delay / FRAME + 1,
            confirmed: 0.0,
            raw: false,
            quiet_run: 0,
            loud_run: 0,
            quiet_on: false,
            guard: 0,
            qref: 0.0,
            gp: GuardParams::from_env(),
            tuning: *tuning,
        };
        denoiser.tune(tuning);
        Ok(denoiser)
    }

    /// Only the model: its output as it is, with this tuning's thresholds and attenuation limit but none of our floor,
    /// mix-back and fall limit. For the benchmark (#1028).
    pub fn set_raw(&mut self) {
        self.raw = true;
    }

    /// Runs the model as DeepFilterNet ships it: its own thresholds (-15, 35, 35 dB), no attenuation
    /// limit, no post-filter, and none of our floor, mix-back and fall limit. For the benchmark (#1028).
    pub fn set_untuned(&mut self) {
        self.raw = true;
        self.model.set_atten_lim(100.0);
        self.model.set_pf_beta(0.0);
        self.model.min_db_thresh = -15.0;
        self.model.max_db_erb_thresh = 35.0;
        self.model.max_db_df_thresh = 35.0;
    }

    /// Which model is running.
    pub fn model(&self) -> crate::noise::NoiseModel {
        self.kind
    }

    /// How late the cleaned voice comes out, in samples.
    pub fn delay(&self) -> usize {
        self.delay
    }

    /// Tune the model and the smoothing from the next frame (the model keeps
    /// its state, so a voice in the middle of a word is not cut).
    pub fn tune(&mut self, tuning: &NoiseTuning) {
        if self.raw {
            return;
        }
        let tuning = tuning.clamped();
        self.model.set_atten_lim(tuning.atten_limit_db);
        self.model
            .set_pf_beta(if tuning.post_filter { tuning.post_filter_beta } else { 0.0 });
        self.model.min_db_thresh = tuning.min_snr_db;
        self.model.max_db_erb_thresh = tuning.max_erb_snr_db;
        self.model.max_db_df_thresh = tuning.max_df_snr_db;
        self.tuning = tuning;
    }

    /// What the model itself is set to, read back from it (for tests).
    #[cfg(test)]
    pub fn model_settings(&self) -> (Option<f32>, bool, f32, f32, f32, f32) {
        let m = &self.model;
        (m.atten_lim, m.post_filter, m.post_filter_beta, m.min_db_thresh, m.max_db_erb_thresh, m.max_db_df_thresh)
    }

    /// The smoothing's settings: (floor margin as amplitude, fall per frame, dB).
    #[cfg(test)]
    pub fn smoothing(&self) -> (f32, f32) {
        (self.keep(), self.tuning.max_fall_db)
    }

    /// What a frame over the floor keeps, as amplitude.
    fn keep(&self) -> f32 {
        10f32.powf(self.tuning.floor_margin_db / 20.0)
    }

    /// One 10 ms frame (480 samples, full scale ±1), cleaned in place; what
    /// comes out is [`DELAY`] behind what went in. A frame the model fails
    /// on goes out as it came.
    pub fn process(&mut self, frame: &mut [f32]) {
        if frame.len() != FRAME {
            return;
        }
        self.input
            .iter_mut()
            .zip(frame.iter())
            .for_each(|(i, s)| *i = *s);
        self.history.extend(frame.iter());
        let came: Vec<f32> = self.history.drain(..FRAME).collect();
        let before = energy(&came);
        if self.gp.on && !self.raw {
            let w: Vec<f32> = self.history.iter().copied().collect();
            let ahead: f32 = if self.gp.look { w.chunks_exact(FRAME).map(energy).fold(before, f32::max) } else { before };
            if self.gp.refc == 2 && self.quiet_on && self.guard == 0 {
                if self.qref == 0.0 {
                    self.qref = self.floor();
                } else if before < self.qref * self.gp.cap {
                    self.qref = 0.95 * self.qref + 0.05 * before;
                } else {
                    self.qref *= 1.0023;
                }
            }
            let refe = match self.gp.refc { 0 => self.noise, 1 => self.floor(), _ => self.qref };
            let armed = !self.gp.armed || self.quiet_on || self.guard > 0;
            let over = w.chunks_exact(FRAME).filter(|c| energy(c) > self.gp.ratio * refe).count();
            let crest_ok = self.gp.crest <= 0.0 || {
                let peak = w.iter().fold(0.0f32, |m, x| m.max(x.abs()));
                let rms = (energy(&w) / w.len() as f32).sqrt();
                rms > 0.0 && peak / rms < self.gp.crest
            };
            if armed && refe > 0.0 && ahead > self.gp.ratio * refe && over >= self.gp.need && crest_ok && (self.gp.pitch <= 0.0 || voicing(&w) >= self.gp.pitch) {
                self.guard = self.gp.hold;
            }
        }
        if self.gp.trace && !self.raw {
            let w: Vec<f32> = self.history.iter().copied().collect();
            let db = |e: f32| 10.0 * (e / 480.0 + 1e-12).log10();
            let peak = w.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            let rms = (energy(&w) / w.len() as f32).sqrt();
            let fr: Vec<f32> = w.chunks_exact(FRAME).map(energy).collect();
            eprintln!("D {:.1} {:.1} {:.1} {:.1} {:.2} {:.1} {:.1} {:.1} {:.1}", db(before), db(fr[0]), db(fr[1]), db(fr[2]), voicing(&w), peak / rms.max(1e-9), db(self.qref), db(self.noise), db(self.confirmed));
        }
        let guarded = self.guard > 0;
        if guarded {
            self.guard -= 1;
            if self.gp.quiet_off {
                self.quiet_on = false;
                self.quiet_run = 0;
            }
        }
        let quiet = !self.raw && self.tuning.smoothing() && self.quiet_on;
        if self.raw {
        } else if quiet {
            self.model.set_atten_lim(QUIET_ATTEN_DB);
        } else {
            self.model.set_atten_lim(self.tuning.atten_limit_db);
        }
        let lsnr = match self.model.process(self.input.view(), self.output.view_mut()) {
            Ok(l) => l,
            Err(_) => return,
        };
        if self.gp.trace {
            let db = |e: f32| 10.0 * (e / 480.0 + 1e-12).log10();
            let w: Vec<f32> = self.history.iter().copied().collect();
            eprintln!("V ahead {:.0} qref {:.0} voicing {:.2}", db(w.chunks_exact(FRAME).map(energy).fold(before, f32::max)), db(self.qref), voicing(&w));
            eprintln!("T lsnr {lsnr:.1} in {:.0} out {:.0} noise {:.0} conf {:.0} quiet {} guard {}", db(before), db(energy(self.output.as_slice().unwrap_or_default())), db(self.noise), db(self.confirmed), self.quiet_on as u8, guarded as u8);
        }
        self.quiet_run = if lsnr < QUIET_LSNR { self.quiet_run + 1 } else { 0 };
        self.loud_run = if lsnr < QUIET_EXIT_LSNR { 0 } else { self.loud_run + 1 };
        if self.quiet_run >= QUIET_FRAMES {
            self.quiet_on = true;
        } else if self.loud_run >= QUIET_EXIT || lsnr >= QUIET_EXIT_NOW {
            self.quiet_on = false;
        }
        self.run += 1;
        self.follow_noise(before);
        if self.run <= self.delay / FRAME {
            // The model's output is still of frames from before the gap.
            self.hold(frame, &came, before);
            return;
        }
        let after = energy(self.output.as_slice().unwrap_or_default());
        if before > 1e-9 && after < before * 0.0631 {
            self.confirmed = if self.confirmed == 0.0 { before } else { 0.95 * self.confirmed + 0.05 * before };
        }
        if self.raw || !self.tuning.smoothing() {
            // The model's own output (the benchmark found our floor and fall limit leak noise and only cost speech, #1028).
            self.gain = 1.0;
            frame.iter_mut().zip(self.output.iter()).for_each(|(s, o)| *s = o.clamp(-1.0, 1.0));
            return;
        }
        // The model's gain for the frame, then the least it may have.
        let gain = if before > 1e-9 {
            (after / before).sqrt().min(1.0)
        } else {
            1.0
        };
        let guard_sp = if guarded && before > 1e-9 {
            let refe = match self.gp.refc { 0 => self.noise, 1 => self.floor(), _ => self.qref };
            (1.0 - self.gp.over * refe / before).max(0.0).sqrt() * self.keep()
        } else {
            0.0
        };
        let least = if self.quiet_on {
            (self.gain * 10f32.powf(-QUIET_FALL_DB / 20.0)).max(guard_sp)
        } else {
            (self.gain * self.fall()).max(self.speech(before) * self.keep()).max(guard_sp)
        };
        let mix = (least - gain).max(0.0);
        self.gain = gain.max(least);
        frame
            .iter_mut()
            .zip(self.output.iter().zip(&came))
            .for_each(|(s, (o, c))| *s = (o + mix * c).clamp(-1.0, 1.0));
    }

    /// One frame without the model, when the capture is behind and must
    /// catch up (#101): as late as the model's frames, so nothing repeats
    /// or jumps, and kept as speech or lowered as noise by its energy over
    /// the noise floor alone. The model misses the frame, so the next
    /// the model's look-ahead frames it cleans (its output is still of frames before
    /// the gap) go out this way too.
    pub fn pass(&mut self, frame: &mut [f32]) {
        if frame.len() != FRAME {
            return;
        }
        self.history.extend(frame.iter());
        let came: Vec<f32> = self.history.drain(..FRAME).collect();
        let before = energy(&came);
        self.follow_noise(before);
        self.run = 0;
        self.quiet_run = 0;
        self.loud_run = 0;
        self.quiet_on = false;
        self.hold(frame, &came, before);
    }

    /// `came` out as `frame`, at the gain its energy over the noise floor
    /// gives (a voice keeps all of itself, noise goes down to the limit),
    /// falling no faster than the fall rate.
    fn hold(&mut self, frame: &mut [f32], came: &[f32], before: f32) {
        let limit = 10f32.powf(-self.tuning.atten_limit_db / 20.0);
        self.gain = (self.gain * self.fall()).max(self.speech(before)).max(limit).min(1.0);
        frame
            .iter_mut()
            .zip(came)
            .for_each(|(s, c)| *s = (c * self.gain).clamp(-1.0, 1.0));
    }

    /// The noise floor follows the quietest frame lately.
    fn follow_noise(&mut self, before: f32) {
        if before > 1e-9 && (self.noise == 0.0 || before < self.noise) {
            self.noise = before;
        } else {
            self.noise *= 10f32.powf(FLOOR_RISE_DB / 10.0);
        }
    }

    /// How much of a frame of energy `before` is above the noise floor
    /// (amplitude; 0 for noise).
    fn speech(&self, before: f32) -> f32 {
        if before > 1e-9 {
            (1.0 - SPEECH_OVER * self.floor() / before).max(0.0).sqrt()
        } else {
            0.0
        }
    }

    /// The noise floor now: what the model took down if it has, else the quietest frame lately.
    fn floor(&self) -> f32 {
        if self.confirmed > 0.0 { self.confirmed } else { self.noise }
    }

    /// The most the gain falls per frame (amplitude).
    fn fall(&self) -> f32 {
        10f32.powf(-self.tuning.max_fall_db / 20.0)
    }
}

fn energy(x: &[f32]) -> f32 {
    x.iter().map(|s| s * s).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::imp::speech_fixture::{change_db, noisy_speech};

    #[test]
    fn strong_suppression_takes_noise_out_of_pauses_and_keeps_the_voice() {
        let speech = noisy_speech(10, 0.05, 0.03);
        let mix = speech.mix();
        let mut denoiser = Denoiser::new(&NoiseTuning::default()).expect("model");
        let mut out = mix.clone();
        for frame in out.chunks_exact_mut(FRAME) {
            denoiser.process(frame);
        }
        let pauses = change_db(&mix, &out, &speech.pause, DELAY);
        let voice = change_db(&mix, &out, &speech.speech, DELAY);
        eprintln!("strong: pauses {pauses:.1} dB, voice {voice:.1} dB");
        assert!(
            pauses <= -10.0,
            "noise between phrases only {pauses:.1} dB down"
        );
        assert!(voice >= -3.0, "the voice lost {voice:.1} dB (over half)");
    }

    /// Frames passed without the model (the capture catching up, #101) keep
    /// the voice, as late as the model's frames, and the frames after them
    /// do not replay audio from before the gap: every frame of speech out
    /// matches the speech that went in [`DELAY`] earlier.
    #[test]
    fn frames_passed_without_the_model_keep_the_voice_in_time() {
        let speech = noisy_speech(10, 0.05, 0.03);
        let mix = speech.mix();
        let mut denoiser = Denoiser::new(&NoiseTuning::default()).expect("model");
        let mut out = mix.clone();
        for (i, frame) in out.chunks_exact_mut(FRAME).enumerate() {
            // 5 of every 40 frames passed, in a row.
            if i % 40 >= 35 {
                denoiser.pass(frame);
            } else {
                denoiser.process(frame);
            }
        }
        let voice = change_db(&mix, &out, &speech.speech, DELAY);
        let pauses = change_db(&mix, &out, &speech.pause, DELAY);
        eprintln!("with passes: pauses {pauses:.1} dB, voice {voice:.1} dB");
        assert!(voice >= -3.0, "the voice lost {voice:.1} dB");
        assert!(pauses <= -6.0, "noise between phrases only {pauses:.1} dB down");
        // Each frame out is the frame that came DELAY before it, the ones
        // just after the passes (the model starting again) too: compared
        // where the voice is loud.
        let loud = 4.0 * energy(&speech.noise[..FRAME]) + 0.1;
        let mut worst = (1.0f32, 0);
        for f in DELAY / FRAME..out.len() / FRAME {
            let start = f * FRAME;
            let o = &out[start..start + FRAME];
            let i = &mix[start - DELAY..start - DELAY + FRAME];
            let dot: f32 = o.iter().zip(i).map(|(a, b)| a * b).sum();
            let norm = (energy(o) * energy(i)).sqrt();
            if energy(i) > loud && norm > 0.0 && dot / norm < worst.0 {
                worst = (dot / norm, f);
            }
        }
        eprintln!("worst {worst:?}");
        assert!(worst.0 > 0.6, "frame {} out matches what came only {:.2}", worst.1, worst.0);
    }

    fn low_delay_tuning() -> NoiseTuning {
        NoiseTuning {
            model: crate::noise::NoiseModel::DeepFilterNet3LowDelay,
            ..NoiseTuning::default()
        }
    }

    /// Without the downloaded file the low-delay choice falls back to the
    /// built-in model, which says so by its delay.
    #[test]
    fn the_low_delay_model_falls_back_to_the_built_in_one_until_it_is_there() {
        let _guard = crate::noise_model::tests::DIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::noise_model::set_model_dir(std::env::temp_dir().join("morpheus-no-model-here"));
        let denoiser = Denoiser::new(&low_delay_tuning()).expect("the built-in model");
        assert_eq!(denoiser.delay(), crate::noise::DFN_DELAY);
        assert_eq!(denoiser.model(), crate::noise::NoiseModel::DeepFilterNet3);
    }

    /// With the file there (the one in the crate's checkout, as downloaded)
    /// the model loads, runs 10 ms behind (the built-in one 30), and still
    /// takes the noise out of pauses and keeps the voice.
    #[test]
    fn the_low_delay_model_runs_ten_ms_behind_and_suppresses() {
        let _guard = crate::noise_model::tests::DIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let Some(file) = crate::noise_model::tests::checkout_model() else {
            eprintln!("DeepFilterNet checkout not found; skipping");
            return;
        };
        let dir = std::env::temp_dir().join(format!("morpheus-ll-model-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::copy(&file, dir.join(crate::noise_model::LOW_DELAY_FILE)).expect("copy");
        crate::noise_model::set_model_dir(dir.clone());
        let mut denoiser = Denoiser::new(&low_delay_tuning()).expect("model");
        assert_eq!(denoiser.model(), crate::noise::NoiseModel::DeepFilterNet3LowDelay);
        assert_eq!(denoiser.delay(), 480, "10 ms");
        let speech = noisy_speech(10, 0.05, 0.03);
        let mix = speech.mix();
        let mut out = mix.clone();
        for frame in out.chunks_exact_mut(FRAME) {
            denoiser.process(frame);
        }
        let pauses = change_db(&mix, &out, &speech.pause, 480);
        let voice = change_db(&mix, &out, &speech.speech, 480);
        eprintln!("low delay: pauses {pauses:.1} dB, voice {voice:.1} dB");
        assert!(pauses <= -10.0, "noise between phrases only {pauses:.1} dB down");
        assert!(voice >= -3.0, "the voice lost {voice:.1} dB");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
