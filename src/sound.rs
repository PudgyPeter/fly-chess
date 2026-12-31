//! Sound effects, synthesised here and played with the Windows sound system.
use std::sync::OnceLock;

#[derive(Clone, Copy)]
pub enum Sound {
    Move,
    Capture,
    Check,
    End,
    LowTime,
}

const RATE: u32 = 44_100;

/// One decaying tone; `noise` mixes in a knock, like wood on wood.
struct Hit {
    at: f32,
    pitch: f32,
    decay: f32,
    volume: f32,
    noise: f32,
}

fn wav(length: f32, hits: &[Hit]) -> Vec<u8> {
    let mut samples = vec![0.0f32; (length * RATE as f32) as usize];
    let mut seed = 0x2545_f491u32;
    for h in hits {
        let start = (h.at * RATE as f32) as usize;
        let mut smooth = 0.0;
        for (i, s) in samples.iter_mut().enumerate().skip(start) {
            let t = (i - start) as f32 / RATE as f32;
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            smooth += 0.35 * ((seed as f32 / u32::MAX as f32) * 2.0 - 1.0 - smooth);
            let tone = (std::f32::consts::TAU * h.pitch * t).sin();
            *s += h.volume * (-t / h.decay).exp() * (tone * (1.0 - h.noise) + smooth * 2.0 * h.noise) * (t * 1500.0).min(1.0);
        }
    }
    let data = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend(b"RIFF");
    out.extend((36 + data).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes()); // PCM
    out.extend(1u16.to_le_bytes()); // mono
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(data.to_le_bytes());
    for s in samples {
        out.extend(((s.clamp(-1.0, 1.0) * 30_000.0) as i16).to_le_bytes());
    }
    out
}

pub fn bank() -> &'static [Vec<u8>; 5] {
    static BANK: OnceLock<[Vec<u8>; 5]> = OnceLock::new();
    BANK.get_or_init(|| {
        let hit = |at, pitch, decay, volume, noise| Hit { at, pitch, decay, volume, noise };
        [
            wav(0.12, &[hit(0.0, 190.0, 0.018, 0.8, 0.6)]),
            wav(0.18, &[hit(0.0, 140.0, 0.030, 0.9, 0.75), hit(0.035, 260.0, 0.015, 0.5, 0.7)]),
            wav(0.25, &[hit(0.0, 190.0, 0.018, 0.7, 0.6), hit(0.02, 880.0, 0.07, 0.4, 0.0)]),
            wav(0.9, &[hit(0.0, 523.25, 0.25, 0.3, 0.0), hit(0.12, 659.25, 0.25, 0.3, 0.0), hit(0.24, 783.99, 0.3, 0.3, 0.0)]),
            wav(0.3, &[hit(0.0, 1200.0, 0.03, 0.4, 0.0), hit(0.14, 1200.0, 0.03, 0.4, 0.0)]),
        ]
    })
}

pub fn play(sound: Sound) {
    let data = &bank()[sound as usize];
    #[cfg(windows)]
    {
        #[link(name = "winmm")]
        unsafe extern "system" {
            fn PlaySoundW(sound: *const u8, module: *const core::ffi::c_void, flags: u32) -> i32;
        }
        const ASYNC: u32 = 0x1;
        const NO_DEFAULT: u32 = 0x2;
        const MEMORY: u32 = 0x4;
        // SAFETY: with MEMORY the pointer is a complete WAV file; it lives in a static, so it
        // stays valid while the sound plays in the background.
        unsafe { PlaySoundW(data.as_ptr(), std::ptr::null(), ASYNC | NO_DEFAULT | MEMORY) };
    }
    #[cfg(not(windows))]
    let _ = data;
}
