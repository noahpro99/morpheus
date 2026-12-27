#![allow(clippy::chunks_exact_to_as_chunks)]
#![allow(clippy::expect_used, clippy::unwrap_used)]
//! The speaking ring against the benchmark corpus (#1062): every WAV of a system directory (what `ns_bench`
//! wrote: the capture pipeline's output, 16-bit mono 48 kHz) goes through the exact detector the ring uses
//! ([`RingVad`]), and the ring is scored against the clean speech of the same clip.
//!
//!     cargo run --release -p morpheus-call --example ring_bench -- --sys DIR/strong --clean corpus/clean [--csv out.csv]
//!
//! Noise-only clips (`noiseonly_*`): seconds the ring was lit (all false). Mixes (clip = `<noise>_snrNN_pNNN`, speech = frames within `--ref-db` (25) dB of the clean clip's loudest, its
//! clean speech is `corpus/clean/<same name>`): `missed` = word onsets (speech after 200 ms of none) with the ring
//! not lit within 300 ms of the onset (`--window` frames); `false` = lit seconds further than the hold from any speech; `extra` = lit
//! runs with no speech inside them.
use std::{fs, path::Path};

use morpheus_call::{GATE_HOLD, GATE_LOOKAHEAD, RingVad};

fn read_wav(path: &Path) -> Vec<i16> {
    let b = fs::read(path).expect("read wav");
    let (mut pos, mut data) = (12, None);
    while pos + 8 <= b.len() {
        let id = &b[pos..pos + 4];
        let len = u32::from_le_bytes(b[pos + 4..pos + 8].try_into().unwrap()) as usize;
        if id == b"data" {
            data = Some(&b[pos + 8..(pos + 8 + len).min(b.len())]);
        }
        pos += 8 + len + (len & 1);
    }
    data.expect("data chunk").chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]])).collect()
}

fn speech_frames(clean: &[i16], ref_db: f64) -> Vec<bool> {
    let e: Vec<f64> = clean.chunks_exact(480).map(|f| f.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / 480.0).collect();
    let max = e.iter().cloned().fold(0.0, f64::max);
    e.iter().map(|x| *x > max * 10f64.powf(-ref_db / 10.0)).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(mode) = args.iter().position(|a| a == "--mode").and_then(|i| args.get(i + 1)) {
        // The own ring: the clips through the capture pipeline, the ring from the raw-microphone gate vs from what is sent.
        for post in [false, true] {
            println!("own ring, {} ({mode}):", if post { "post-suppression RingVad" } else { "raw-mic gate" });
            score(&args, Some((mode.clone(), post)));
        }
    } else {
        score(&args, None);
    }
}

fn score(args: &[String], own: Option<(String, bool)>) {
    let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let sys = get("--sys").or_else(|| get("--own")).expect("--sys DIR (a system's wavs) or --own DIR --mode strong (the inputs)");
    let clean_dir = get("--clean").expect("--clean");
    let ref_db: f64 = get("--ref-db").map_or(25.0, |w| w.parse().expect("--ref-db"));
    let window: usize = get("--window").map_or(30, |w| w.parse().expect("--window frames"));
    let mut clips: Vec<_> = fs::read_dir(&sys).unwrap().filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|e| e == "wav")).collect();
    clips.sort();
    let (mut n_only, mut only_frames, mut only_lit, mut only_runs) = (0, 0usize, 0usize, 0usize);
    let (mut onsets, mut missed, mut false_frames, mut extra_runs, mut mix_frames, mut lit_frames, mut speech_total) = (0, 0, 0usize, 0, 0usize, 0usize, 0usize);
    let mut rows = String::from("clip,kind,frames,lit,onsets,missed,false_frames,extra_runs\n");
    for clip in clips {
        let name = clip.file_stem().unwrap().to_string_lossy().to_string();
        let x = read_wav(&clip);
        let mut vad = RingVad::tuned(env("RING_MIN_DB", -58.0), env("RING_MARGIN", 4.0), env("RING_RUN", 3.0) as usize);
        let tracing = get("--trace").is_some_and(|t| name.contains(&t));
        let (t0, t1): (usize, usize) = (get("--from").map_or(0, |v| v.parse().unwrap()), get("--to").map_or(0, |v| v.parse().unwrap()));
        let mut idx = 0usize;
        let lit: Vec<bool> = if let Some((mode, post)) = &own {
            own_lit(&x, mode, *post)
        } else { x
            .chunks_exact(480)
            .map(|f| {
                let r = vad.push(f);
                if tracing && idx >= t0 && idx < t1 {
                    println!("{idx}: level {:.1} thr {:.1} lit {r}", morpheus_call::mic_level_db(f), vad.threshold_db());
                }
                idx += 1;
                r
            })
            .collect() };
        // The ring trails the audio by the gate's look-ahead: the benchmark compares it as the app shows it, against
        // the audio of the same instant (the lookahead frames are the app's own delay of the picture).
        let runs = |l: &[bool]| l.windows(2).filter(|w| !w[0] && w[1]).count() + usize::from(l.first() == Some(&true));
        if name.starts_with("noiseonly_") {
            n_only += 1;
            only_frames += lit.len();
            only_lit += lit.iter().filter(|l| **l).count();
            only_runs += runs(&lit);
            rows += &format!("{name},noise,{},{},,,,{}\n", lit.len(), lit.iter().filter(|l| **l).count(), runs(&lit));
            continue;
        }
        if name.starts_with("cleanonly_") && !Path::new(&clean_dir).join(format!("{name}.wav")).exists() {
            continue;
        }
        let clean_path = Path::new(&clean_dir).join(format!("{name}.wav"));
        let clean_path = if clean_path.exists() { clean_path } else { Path::new(&clean_dir).join(format!("{}.wav", name.replace("cleanonly", "cleanonly"))) };
        let speech = speech_frames(&read_wav(&clean_path), ref_db);
        let n = speech.len().min(lit.len());
        // onsets, as score.py
        let (mut quiet, mut ons) = (20usize, Vec::new());
        for f in 0..n {
            if speech[f] && quiet >= 20 && f + 30 <= n {
                ons.push(f);
            }
            quiet = if speech[f] { 0 } else { quiet + 1 };
        }
        if get("--dump").is_some_and(|d| name.contains(&d)) {
            let line: String = (0..n / 5).map(|i| { let s = (i * 5..i * 5 + 5).any(|f| speech[f]); let l = (i * 5..i * 5 + 5).any(|f| lit[f]); match (s, l) { (true, true) => '#', (true, false) => 's', (false, true) => 'L', _ => '.' } }).collect();
            println!("{name}\n{line}");
        }
        let miss = ons.iter().filter(|&&o| !(o.saturating_sub(3)..(o + window).min(n)).any(|f| lit[f])).count();
        // lit further than the hold (+ ring delay + slack) from any speech
        let near = |f: usize| (f.saturating_sub(GATE_HOLD + GATE_LOOKAHEAD + 10)..=(f + 5).min(n - 1)).any(|g| speech[g]);
        let ff = (0..n).filter(|&f| lit[f] && !near(f)).count();
        // lit runs with no speech inside them (or within the hold before)
        let mut er = 0;
        let mut f = 0;
        while f < n {
            if lit[f] {
                let s = f;
                while f < n && lit[f] {
                    f += 1;
                }
                if !(s.saturating_sub(GATE_HOLD + 10)..f.min(n)).any(|g| speech[g]) {
                    er += 1;
                }
            } else {
                f += 1;
            }
        }
        onsets += ons.len();
        missed += miss;
        false_frames += ff;
        extra_runs += er;
        mix_frames += n;
        lit_frames += lit[..n].iter().filter(|l| **l).count();
        speech_total += speech[..n].iter().filter(|s| **s).count();
        rows += &format!("{name},mix,{n},{},{},{miss},{ff},{er}\n", lit[..n].iter().filter(|l| **l).count(), ons.len());
    }
    let s = |f: usize| f as f64 / 100.0;
    println!(
        "noise-only: {n_only} clips, {:.1} s, lit {:.2} s ({:.1}%), {} lit runs | mixes: onsets {onsets}, missed {missed}, false-lit {:.2} s, extra runs {extra_runs}, lit {:.1} s of {:.1} s (speech {:.1} s)",
        s(only_frames),
        s(only_lit),
        100.0 * only_lit as f64 / only_frames.max(1) as f64,
        only_runs,
        s(false_frames),
        s(lit_frames),
        s(mix_frames),
        s(speech_total)
    );
    if let Some(csv) = get("--csv") {
        fs::write(csv, rows).unwrap();
    }
}

fn env(key: &str, default: f32) -> f32 {
    std::env::var(key).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// The own ring of a clip: the capture pipeline as the app runs it (WebRTC chain, `mode`, the transmit gate),
/// frame by frame; `post`: the ring lit by [`RingVad`] over what is sent, else by the raw-microphone gate's verdict.
/// Both shifted back by the pipeline's delay so they line up with the clean reference.
fn own_lit(x: &[i16], mode: &str, post: bool) -> Vec<bool> {
    use morpheus_call::{BenchPipeline, NoiseSuppression, NoiseTuning};
    let mode = NoiseSuppression::from_key(mode).expect("mode");
    let mut pipe = BenchPipeline::new(mode, NoiseTuning::default().with_switch("auto_gain", false), 0);
    let delay = pipe.delay_samples().div_ceil(480);
    let mut out = Vec::new();
    for chunk in x.chunks_exact(480) {
        let mut frame = chunk.to_vec();
        pipe.process(&mut frame);
        out.push(if post { morpheus_call::own_ring_open() } else { morpheus_call::input_sensitivity().2 });
    }
    out.drain(..delay.min(out.len()));
    out
}
