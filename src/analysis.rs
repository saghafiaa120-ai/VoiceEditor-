use crate::audio::*;
use std::sync::atomic::{AtomicU64, Ordering};
pub static GENERATION: AtomicU64 = AtomicU64::new(0);
#[derive(Default)]
pub struct View {
    pub peaks: Vec<[f32; 2]>,
    pub spectrum: Vec<[u8; 64]>,
    pub overview: Vec<[f32; 2]>,
}
fn spectrum(samples: &[f32]) -> [u8; 64] {
    let mut x = [(0f32, 0f32); 256];
    for (i, v) in samples.as_chunks::<2>().0.iter().take(256).enumerate() {
        let window = 0.5 - 0.5 * (i as f32 * std::f32::consts::TAU / 256.).cos();
        x[(i as u8).reverse_bits() as usize].0 = (v[0] + v[1]) * window * 0.5;
    }
    for stage in 1..=8 {
        let n = 1 << stage;
        for j in 0..n / 2 {
            let (s, c) = (-std::f32::consts::TAU * j as f32 / n as f32).sin_cos();
            for k in (j..256).step_by(n) {
                let (a, b) = x[k];
                let (r, i) = x[k + n / 2];
                let (u, v) = (r * c - i * s, r * s + i * c);
                x[k] = (a + u, b + v);
                x[k + n / 2] = (a - u, b - v);
            }
        }
    }
    std::array::from_fn(|i| {
        let (a, b) = x[i];
        ((a.hypot(b) + 0.001).log10() * 50. + 150.) as u8
    })
}
pub fn track_overview(t: &Track, id: u64, buf: &mut [f32]) -> R<Vec<[f32; 2]>> {
    let mut overview = vec![[0f32; 2]; 2048];
    let mut m = Mixer::new(vec![t.region(0, t.len())]);
    while m.pos < m.end {
        if GENERATION.load(Ordering::Relaxed) != id {
            return Ok(Vec::new());
        }
        let pos = m.pos;
        let n = m.read(buf)?;
        for (i, p) in buf[..n * 2].as_chunks::<2>().0.iter().enumerate() {
            let peak = &mut overview[((pos + i as u64) * 2048 / m.end) as usize];
            for j in 0..2 {
                peak[j] = peak[j].max(p[j].abs());
            }
        }
    }
    Ok(overview)
}
pub fn analyze(
    t: Track,
    start: u64,
    span: u64,
    spec: bool,
    id: u64,
    overview: Vec<[f32; 2]>,
) -> R<View> {
    let mut v = View {
        overview,
        ..View::default()
    };
    let mut buf = vec![0.; 32768];
    if v.overview.is_empty() {
        v.overview = track_overview(&t, id, &mut buf)?;
    }
    if !spec && start == 0 && span == t.len() {
        v.peaks = v.overview.clone();
        return Ok(v);
    }
    let mut m = Mixer::new(vec![t.region(start, start + span)]);
    let width = (if spec { 768 } else { 2048 }).min(span);
    for i in 0..width {
        if GENERATION.load(Ordering::Relaxed) != id {
            break;
        }
        let mut peak = [0f32; 2];
        let mut first = true;
        let end = ((i + 1) * span / width).min(m.end);
        while m.pos < end {
            let size = buf.len().min((end - m.pos) as usize * 2);
            let n = m.read(&mut buf[..size])?;
            if spec && first {
                let mut s = [0.; 512];
                let len = (n * 2).min(512);
                s[..len].copy_from_slice(&buf[..len]);
                if len < 512 {
                    let pos = m.pos;
                    m.read(&mut s[len..])?;
                    m.pos = pos;
                }
                v.spectrum.push(spectrum(&s));
                first = false;
            }
            for p in buf[..2 * n].as_chunks::<2>().0.iter() {
                for j in 0..2 {
                    peak[j] = peak[j].max(p[j].abs());
                }
            }
        }
        v.peaks.push(peak);
    }
    Ok(v)
}
#[cfg(test)]
mod tests {
    #[test]
    fn fft_bin() {
        let samples: Vec<_> = (0..512)
            .map(|i| ((i / 2) as f32 * std::f32::consts::TAU / 32.).sin())
            .collect();
        let s = super::spectrum(&samples);
        assert_eq!(s.iter().position(|v| Some(v) == s.iter().max()), Some(8));
    }
}
