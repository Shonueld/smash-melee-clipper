//! The short "clip marked" chime, played by the app itself so it works while
//! the window is closed to the tray (no web view running).

use std::sync::OnceLock;

/// Two quiet sine notes (A5, E6), 16-bit mono WAV.
fn wav() -> &'static [u8] {
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    WAV.get_or_init(|| {
        let rate = 44_100u32;
        let total = (rate as f32 * 0.45) as usize;
        let mut samples = vec![0f32; total];
        for (i, f) in [880.0f32, 1318.5].iter().enumerate() {
            let start = (i as f32 * 0.09 * rate as f32) as usize;
            let len = (0.3 * rate as f32) as usize;
            for n in 0..len {
                let t = n as f32 / rate as f32;
                let env = if t < 0.01 { t / 0.01 } else { (-(t - 0.01) * 18.0).exp() };
                if let Some(s) = samples.get_mut(start + n) {
                    *s += (2.0 * std::f32::consts::PI * f * t).sin() * env * 0.12;
                }
            }
        }
        let data: Vec<u8> = samples.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
        let mut out = Vec::with_capacity(44 + data.len());
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * 2).to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&data);
        out
    })
}

#[cfg(windows)]
pub fn play() {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    let w = wav();
    unsafe {
        PlaySoundW(w.as_ptr() as *const u16, std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

#[cfg(not(windows))]
pub fn play() {
    let _ = wav();
}

#[cfg(test)]
mod tests {
    #[test]
    fn wav_is_valid() {
        let w = super::wav();
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(&w[8..12], b"WAVE");
        assert!(w.len() > 30_000);
    }
}
