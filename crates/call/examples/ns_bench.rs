#![allow(clippy::chunks_exact_to_as_chunks)]
#![allow(clippy::expect_used, clippy::unwrap_used)]
//! The offline half of the noise-suppression benchmark (#1028): every WAV of a directory (16-bit mono
//! 48 kHz) goes through the capture pipeline the apps run (WebRTC's high-pass, echo canceller and gain
//! control, then Off, Standard or Strong with the input-sensitivity gate), in 10 ms frames, and comes out
//! as a WAV shifted back by the pipeline's own delay so it lines up with the clean reference.
//!
//!     cargo run --release -p morpheus-call --example ns_bench -- \
//!         --in DIR --out DIR [--modes off,standard,strong] [--label NAME] \
//!         [--set atten_limit_db=30] [--switch post_filter=on] [--model dfn3|dfn3ll] [--untuned] [--model-dir DIR]
//!
//! Writes `OUT/<label>/<clip>.wav` and appends one line per clip to `OUT/timing.csv`: the time one frame
//! took (mean, median, 99th percentile, worst; the CPU share is the mean over 10 ms) and the delay.
//! `--label` names the run when it is not just the mode (a tuning being tried).
use std::{fs, io::Write as _, path::Path, time::Instant};

use morpheus_call::{BenchPipeline, NoiseModel, NoiseSuppression, NoiseTuning};

const FRAME: usize = 480;

fn read_wav(path: &Path) -> Vec<i16> {
    let b = fs::read(path).expect("read wav");
    assert!(&b[0..4] == b"RIFF" && &b[8..12] == b"WAVE", "{path:?} is not a WAV");
    let (mut pos, mut data) = (12, None);
    while pos + 8 <= b.len() {
        let id = &b[pos..pos + 4];
        let len = u32::from_le_bytes(b[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body = &b[pos + 8..(pos + 8 + len).min(b.len())];
        if id == b"fmt " {
            let (fmt, ch) = (u16::from_le_bytes([body[0], body[1]]), u16::from_le_bytes([body[2], body[3]]));
            let rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
            let bits = u16::from_le_bytes([body[14], body[15]]);
            assert!(fmt == 1 && ch == 1 && rate == 48_000 && bits == 16, "{path:?}: need 16-bit mono 48 kHz PCM");
        } else if id == b"data" {
            data = Some(body);
        }
        pos += 8 + len + (len & 1);
    }
    data.expect("data chunk").chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]])).collect()
}

fn write_wav(path: &Path, samples: &[i16]) {
    let n = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend(b"RIFF");
    out.extend((36 + n).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(48_000u32.to_le_bytes());
    out.extend(96_000u32.to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(n.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    fs::write(path, out).expect("write wav");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut input, mut out, mut modes, mut label) = (None, None, "off,standard,strong".to_owned(), None);
    let mut tuning = NoiseTuning::default();
    let mut untuned = 0u8;
    let mut i = 0;
    while i < args.len() {
        let value = args.get(i + 1).cloned().unwrap_or_default();
        match args[i].as_str() {
            "--in" => input = Some(value),
            "--out" => out = Some(value),
            "--modes" => modes = value,
            "--label" => label = Some(value),
            "--set" => {
                let (k, v) = value.split_once('=').expect("--set key=value");
                tuning = tuning.with_param(k, v.parse().expect("number"));
            }
            "--switch" => {
                let (k, v) = value.split_once('=').expect("--switch key=on|off");
                tuning = tuning.with_switch(k, v == "on" || v == "true");
            }
            "--untuned" => {
                untuned = 1;
                i += 1;
                continue;
            }
            "--raw" => {
                untuned = 2;
                i += 1;
                continue;
            }
            "--model-dir" => morpheus_call::set_model_dir(value.clone().into()),
            "--model" => tuning.model = NoiseModel::from_key(&value).expect("dfn3 or dfn3ll"),
            other => panic!("unknown argument {other}"),
        }
        i += 2;
    }
    let (input, out) = (input.expect("--in"), out.expect("--out"));
    let mut clips: Vec<_> = fs::read_dir(&input)
        .expect("--in directory")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "wav"))
        .collect();
    clips.sort();
    fs::create_dir_all(&out).expect("out dir");
    let timing_path = Path::new(&out).join("timing.csv");
    let fresh = !timing_path.exists();
    let mut timing = fs::OpenOptions::new().create(true).append(true).open(&timing_path).expect("timing.csv");
    if fresh {
        writeln!(timing, "label,mode,clip,frames,mean_us,p50_us,p99_us,max_us,cpu_share,delay_ms").unwrap();
    }
    for key in modes.split(',') {
        let mode = NoiseSuppression::from_key(key).unwrap_or_else(|| panic!("mode {key}"));
        let label = label.clone().unwrap_or_else(|| key.to_owned());
        let dir = Path::new(&out).join(&label);
        fs::create_dir_all(&dir).expect("label dir");
        for clip in &clips {
            let samples = read_wav(clip);
            let mut pipe = BenchPipeline::new(mode, tuning, untuned);
            assert_eq!(pipe.applied(), mode, "{key}: the model did not load");
            let delay = pipe.delay_samples();
            let flush = delay.div_ceil(FRAME) + 1;
            let mut padded = samples.clone();
            padded.resize(samples.len().div_ceil(FRAME) * FRAME + flush * FRAME, 0);
            let mut done = Vec::with_capacity(padded.len());
            let mut times = Vec::with_capacity(padded.len() / FRAME);
            for chunk in padded.chunks_exact(FRAME) {
                let mut frame = chunk.to_vec();
                let t = Instant::now();
                pipe.process(&mut frame);
                times.push(t.elapsed().as_nanos() as f64 / 1000.0);
                done.extend(frame);
            }
            let aligned = &done[delay..delay + samples.len()];
            let name = clip.file_stem().unwrap().to_string_lossy();
            write_wav(&dir.join(format!("{name}.wav")), aligned);
            times.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let mean = times.iter().sum::<f64>() / times.len() as f64;
            let at = |q: f64| times[((times.len() - 1) as f64 * q) as usize];
            writeln!(
                timing,
                "{label},{key},{name},{},{mean:.1},{:.1},{:.1},{:.1},{:.4},{:.1}",
                times.len(),
                at(0.5),
                at(0.99),
                times[times.len() - 1],
                mean / 10_000.0,
                delay as f64 / 48.0
            )
            .unwrap();
        }
        eprintln!("{label}: {} clips", clips.len());
    }
}
