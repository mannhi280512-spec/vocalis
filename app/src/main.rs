#![deny(unsafe_op_in_unsafe_fn)]

//! Vocalis composition root (`vocalis.exe`).

use std::env;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();

    if let Some(pos) = args.iter().position(|a| a == "--record-fixture") {
        let out_path = args
            .get(pos + 1)
            .map(PathBuf::from)
            .context("Thiếu đường dẫn file sau --record-fixture <path.wav>")?;

        let seconds: u64 = args
            .iter()
            .position(|a| a == "--seconds")
            .and_then(|i| args.get(i + 1))
            .map(|s| s.parse::<u64>().context("Giá trị --seconds không hợp lệ"))
            .transpose()?
            .unwrap_or(3);

        if seconds == 0 || seconds > 30 {
            bail!("--seconds phải trong khoảng 1..=30");
        }

        println!(
            "Đang thu âm {seconds} giây từ micro mặc định -> {} ...",
            out_path.display()
        );
        let pcm =
            core_audio::record_default_mic_16k_mono(seconds).map_err(|e| anyhow::anyhow!(e))?;

        if let Some(parent) = out_path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }

        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&out_path, spec)
            .with_context(|| format!("Không tạo được file WAV {}", out_path.display()))?;
        for sample in &pcm {
            writer.write_sample(*sample)?;
        }
        writer.finalize()?;
        println!(
            "Đã lưu {} mẫu ({:.2} s @ 16 kHz mono i16) tại {}",
            pcm.len(),
            pcm.len() as f32 / 16_000.0,
            out_path.display()
        );
        return Ok(());
    }

    println!(
        "vocalis: Phase 0 ready. Dùng `--record-fixture <path.wav> [--seconds 3]` để thu mẫu WAV."
    );
    Ok(())
}
