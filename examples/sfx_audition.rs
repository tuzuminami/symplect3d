//! Writes every sound effect into one WAV to listen to, and prints when each one starts.
//!
//! ```text
//! cargo run --release --example sfx_audition -- out/sfx-audition.wav
//! ```

use std::io;

use symplect3d::audio::{
    save_wav_unscaled, synthesize_sfx, FootstepGround, ImpactMaterial, Sfx, SfxParams,
};

const RATE: usize = 48_000;

fn main() -> io::Result<()> {
    let path = std::env::args().nth(1);
    let path = path.unwrap_or_else(|| "out/sfx-audition.wav".into());

    let step = |ground, wetness| Sfx::Footstep { ground, wetness };
    let cloth = |seconds, speed| Sfx::ClothRustle { seconds, speed };
    let mut sounds: Vec<(Sfx, &str)> = Sfx::PRESETS.iter().map(|&sfx| (sfx, "")).collect();
    sounds.extend([
        (step(FootstepGround::Concrete, 1.0), " wet"),
        (step(FootstepGround::Limestone, 1.0), " wet"),
        (step(FootstepGround::Basalt, 1.0), " wet"),
        (step(FootstepGround::Snow, 1.0), " wet"),
        (cloth(0.3, 2.0), " short and fast"),
        (cloth(1.5, 0.3), " long and slow"),
    ]);

    let mut track: Vec<f32> = vec![0.0; RATE / 2];
    let mut add = |label: &str, sfx, strength, size, seed| -> io::Result<()> {
        let sound = synthesize_sfx(
            sfx,
            SfxParams {
                strength,
                size,
                seed,
            },
        )?;
        println!(
            "{:7.3} s  {label}, strength {strength}, size {size}, seed {seed}",
            track.len() as f64 / RATE as f64
        );
        track.extend(sound);
        track.extend([0.0; RATE / 4]);
        Ok(())
    };
    for (sfx, setting) in sounds {
        let label = format!("{}{setting}", sfx.name());
        // Three variations, a soft and a hard one, and a small and a large one.
        for seed in 0..3 {
            add(&label, sfx, 0.7, 1.0, seed)?;
        }
        for (strength, size) in [(0.2, 1.0), (1.0, 1.0), (0.7, 0.4), (0.7, 2.5)] {
            add(&label, sfx, strength, size, 0)?;
        }
    }
    // A walk from dry stone over a wet patch into the snow.
    for i in 0..12_u32 {
        let (ground, wetness) = match i {
            0..=3 => (FootstepGround::Limestone, 0.0),
            4..=7 => (FootstepGround::Limestone, 0.9),
            _ => (FootstepGround::Snow, 0.0),
        };
        add("walk", step(ground, wetness), 0.55, 1.0, 100 + i)?;
    }
    // A stone that falls and comes to rest.
    for (i, strength) in [1.0, 0.6, 0.36, 0.2, 0.1].into_iter().enumerate() {
        let stone = Sfx::Impact(ImpactMaterial::Stone);
        add("falling stone", stone, strength, 1.0, i as u32)?;
    }

    let stereo: Vec<_> = track.iter().map(|&s| [s, s]).collect();
    if let Some(parent) = std::path::Path::new(&path).parent() {
        std::fs::create_dir_all(parent)?;
    }
    let report = save_wav_unscaled(&stereo, &path)?;
    println!("{path}: {report:?}");
    Ok(())
}
