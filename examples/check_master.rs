//! Read and write stereo f32le for comparison with external loudness meters.
use anyhow::{Context, Result, ensure};
use clap::Parser;
use kaudio::{dsp::amp, master::StereoMaster};
use std::{
    fs::File,
    io::{BufReader, BufWriter, Read, Write},
    path::PathBuf,
};

#[derive(Parser)]
struct Args {
    input: PathBuf,
    output: PathBuf,
    #[arg(long, default_value_t = 48000)]
    rate: u32,
    #[arg(long, allow_hyphen_values=true, default_value_t=-1.0)]
    ceiling: f32,
    #[arg(long, allow_hyphen_values = true)]
    target: Option<f32>,
}
fn main() -> Result<()> {
    let args = Args::parse();
    ensure!(
        [44100, 48000].contains(&args.rate),
        "Expected 44100 or 48000 Hz"
    );
    ensure!(
        args.ceiling.is_finite() && (-60.0..=0.0).contains(&args.ceiling),
        "Invalid ceiling"
    );
    let file = File::open(args.input)?;
    let length = file.metadata()?.len();
    ensure!(
        length % 8 == 0 && length > 0,
        "Expected interleaved stereo f32le"
    );
    let mut src = BufReader::new(file);
    let mut dst =
        BufWriter::new(File::create_new(args.output).context("Choose an unused output path")?);
    let mut master = StereoMaster::new(args.rate, 1.0, amp(args.ceiling), args.target)?;
    let mut remaining = length / 8;
    let delay = StereoMaster::lookahead_frames(args.rate);
    let mut flush = delay;
    let mut skip = delay;
    let mut buffer = [0u8; 4096];
    let mut samples = [0.0; 1024];
    let mut final_levels = None;
    let mut max_in = -120.0_f32;
    let mut max_out = -120.0_f32;
    while remaining > 0 || flush > 0 {
        let frames = if remaining > 0 {
            let count = remaining.min(512) as usize;
            src.read_exact(&mut buffer[..count * 8])?;
            for (sample, bytes) in samples
                .iter_mut()
                .zip(buffer[..count * 8].as_chunks::<4>().0)
            {
                *sample = f32::from_le_bytes(*bytes);
            }
            remaining -= count as u64;
            count
        } else {
            let count = flush.min(512);
            flush -= count;
            samples[..count * 2].fill(0.0);
            count
        };
        master.process(&mut samples[..frames * 2], false)?;
        let start = skip.min(frames);
        skip -= start;
        for (i, sample) in samples[start * 2..frames * 2].iter().enumerate() {
            buffer[i * 4..i * 4 + 4].copy_from_slice(&sample.to_le_bytes());
        }
        dst.write_all(&buffer[..(frames - start) * 8])?;
        let (before, after) = master.meters();
        if remaining == 0 && final_levels.is_none() {
            final_levels = Some((before.short_term, after.short_term));
        }
        max_in = max_in.max(before.true_peak.unwrap_or(-120.0));
        max_out = max_out.max(after.true_peak.unwrap_or(-120.0));
    }
    dst.flush()?;
    println!(
        "{}",
        serde_json::json!({"last_short_term_lufs":final_levels, "input_max_dbtp":max_in, "output_max_dbtp":max_out, "lookahead_frames":delay})
    );
    Ok(())
}
