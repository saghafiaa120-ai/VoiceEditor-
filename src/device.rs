use crate::audio::*;
use std::{
    io::{self, Write},
    ptr::{null_mut, read_volatile},
    sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
    time::Duration,
};
use windows_sys::Win32::Media::Audio::*;
pub struct Transport {
    pub stop: AtomicBool,
    pub pause: AtomicBool,
    pub frame: AtomicU64,
    pub peak: [AtomicU32; 2],
    pub volume: AtomicU32,
    pub gains: Vec<AtomicU32>,
}
impl Default for Transport {
    fn default() -> Self {
        Self {
            stop: false.into(),
            pause: false.into(),
            frame: 0.into(),
            peak: [0.into(), 0.into()],
            volume: 100.into(),
            gains: Vec::new(),
        }
    }
}
fn check(n: u32) -> R<()> {
    if n == 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "Windows audio error {n}. Check default device and microphone access."
        )))
    }
}
const FRAMES: usize = 2048;
const COUNT: usize = 5;
// Each prepared header and its PCM storage stay fixed until reset and unprepare.
pub fn stream(input: bool, p: Project, start: u64, state: &Transport) -> R<Option<Track>> {
    let mut mix = Mixer::new(p);
    mix.pos = start.min(mix.end);
    let path = fresh();
    let mut file = if input {
        Some(io::BufWriter::new(std::fs::File::create(&path)?))
    } else {
        None
    };
    let mut data = vec![[0i16; FRAMES * 2]; COUNT];
    let mut headers = vec![WAVEHDR::default(); COUNT];
    let mut tmp = vec![0.; FRAMES * 2];
    let mut dev = null_mut();
    let size = std::mem::size_of::<WAVEHDR>() as u32;
    let fmt = WAVEFORMATEX {
        wFormatTag: 1,
        nChannels: 2,
        nSamplesPerSec: 48000,
        nAvgBytesPerSec: 192000,
        nBlockAlign: 4,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    unsafe {
        check(if input {
            waveInOpen(&mut dev, WAVE_MAPPER, &fmt, 0, 0, 0)
        } else {
            waveOutOpen(&mut dev, WAVE_MAPPER, &fmt, 0, 0, 0)
        })?;
        let mut ready = 0;
        let res = (|| -> R<()> {
            for (h, d) in headers.iter_mut().zip(&mut data) {
                h.lpData = d.as_mut_ptr().cast();
                h.dwBufferLength = (FRAMES * 4) as u32;
                check(if input {
                    waveInPrepareHeader(dev, h, size)
                } else {
                    waveOutPrepareHeader(dev, h, size)
                })?;
                ready += 1;
                if input {
                    check(waveInAddBuffer(dev, h, size))?;
                }
            }
            if input {
                check(waveInStart(dev))?;
            }
            let mut i = 0;
            let mut queued = [false; COUNT];
            let mut paused = false;
            let mut stopping = false;
            loop {
                if state.stop.load(Relaxed) && !stopping {
                    if !input {
                        break;
                    }
                    check(waveInReset(dev))?;
                    stopping = true;
                }
                if !input && paused != state.pause.load(Relaxed) {
                    paused = !paused;
                    check(if paused {
                        waveOutPause(dev)
                    } else {
                        waveOutRestart(dev)
                    })?;
                }
                let h = &mut headers[i];
                let d = &mut data[i];
                if (input || queued[i]) && read_volatile(std::ptr::addr_of!(h.dwFlags)) & 1 == 0 {
                    std::thread::sleep(Duration::from_millis(4));
                    continue;
                }
                if input || queued[i] {
                    let n = if input {
                        h.dwBytesRecorded
                    } else {
                        h.dwBufferLength
                    } as usize
                        / 4;
                    if input && n == 0 && stopping {
                        break;
                    }
                    let mut peaks = [0u32; 2];
                    for (j, s) in d[..n * 2].iter().enumerate() {
                        peaks[j % 2] = peaks[j % 2].max(s.unsigned_abs() as u32);
                        if let Some(w) = &mut file {
                            w.write_all(&(*s as f32 / 32768.).to_le_bytes())?
                        }
                    }
                    for (a, v) in state.peak.iter().zip(peaks) {
                        a.store(v, Relaxed)
                    }
                    state.frame.fetch_add(n as u64, Relaxed);
                    queued[i] = false;
                }
                if input {
                    if !stopping {
                        check(waveInAddBuffer(dev, h, size))?
                    } else {
                        h.dwBytesRecorded = 0;
                    }
                } else {
                    mix.update_gains(state.gains.iter().map(|g| f32::from_bits(g.load(Relaxed))));
                    let n = mix.read(&mut tmp)?;
                    if n > 0 {
                        let gain = state.volume.load(Relaxed) as f32 * 327.67;
                        for (s, v) in d.iter_mut().zip(&tmp) {
                            *s = (*v * gain) as i16
                        }
                        h.dwBufferLength = (n * 4) as u32;
                        check(waveOutWrite(dev, h, size))?;
                        queued[i] = true;
                    } else if !queued.contains(&true) {
                        break;
                    }
                }
                i = (i + 1) % COUNT;
            }
            Ok(())
        })();
        if input {
            waveInReset(dev);
        } else {
            waveOutReset(dev);
        }
        for h in headers.iter_mut().take(ready) {
            if input {
                waveInUnprepareHeader(dev, h, size);
            } else {
                waveOutUnprepareHeader(dev, h, size);
            }
        }
        if input {
            waveInClose(dev);
        } else {
            waveOutClose(dev);
        }
        res?;
    }
    if let Some(mut f) = file {
        f.flush()?;
        drop(f);
        if path.metadata()?.len() == 0 {
            std::fs::remove_file(path)?;
            return Err(io::Error::other("No microphone samples received"));
        }
        Ok(Some(Track::new(path, "Recording".into())?))
    } else {
        Ok(None)
    }
}
