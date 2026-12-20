use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
pub type R<T> = io::Result<T>;
pub const RATE: u64 = 48000;
pub fn dir() -> PathBuf {
    if cfg!(test) {
        return PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("unit-{}", std::process::id()));
    }
    std::env::var_os("VOICE_EDITOR_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("VoiceEditor")
        })
}
pub fn fresh() -> PathBuf {
    static ID: AtomicU64 = AtomicU64::new(0);
    dir().join(format!(
        "{}-{}-{}.raw",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        ID.fetch_add(1, Ordering::Relaxed)
    ))
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq, Hash)]
pub struct Clip {
    pub path: PathBuf,
    pub start: u64,
    pub len: u64,
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Track {
    pub name: String,
    pub clips: Vec<Clip>,
    pub gain: f32,
    pub offset: u64,
    pub mute: bool,
    #[serde(default)]
    pub background: bool,
    #[serde(default)]
    pub duck: bool,
}
pub type Project = Vec<Track>;
impl Track {
    pub fn new(path: PathBuf, name: String) -> R<Self> {
        let len = path.metadata()?.len() / 8;
        if len == 0 {
            return Err(io::Error::other("Empty audio"));
        }
        Ok(Self {
            name,
            clips: vec![Clip {
                path,
                start: 0,
                len,
            }],
            gain: 1.,
            offset: 0,
            mute: false,
            background: false,
            duck: false,
        })
    }
    pub fn len(&self) -> u64 {
        self.clips.iter().map(|c| c.len).sum()
    }
    pub fn slice(&self, a: u64, b: u64) -> Vec<Clip> {
        let mut pos = 0;
        self.clips
            .iter()
            .filter_map(|c| {
                let from = a.saturating_sub(pos);
                let to = b.saturating_sub(pos).min(c.len);
                pos += c.len;
                (from < to).then(|| Clip {
                    path: c.path.clone(),
                    start: c.start + from,
                    len: to - from,
                })
            })
            .collect()
    }
    pub fn splice(&mut self, a: u64, b: u64, insert: &[Clip]) {
        let mut v = self.slice(0, a);
        v.extend_from_slice(insert);
        v.extend(self.slice(b, self.len()));
        self.clips = v;
    }
    pub fn region(&self, a: u64, b: u64) -> Self {
        Self {
            clips: self.slice(a, b),
            offset: 0,
            mute: false,
            background: false,
            duck: false,
            gain: 1.,
            name: self.name.clone(),
        }
    }
}
pub struct Mixer {
    tracks: Project,
    files: Vec<Option<(PathBuf, File)>>,
    pub pos: u64,
    pub end: u64,
    buf: Vec<u8>,
    bed: Vec<f32>,
    envelope: f32,
}
pub fn mix_end(tracks: &[Track]) -> u64 {
    let voice_end = tracks
        .iter()
        .filter(|t| !t.background && !t.mute && t.len() > 0)
        .map(|t| t.offset + t.len())
        .max();
    voice_end.unwrap_or_else(|| {
        tracks
            .iter()
            .filter(|t| !t.mute)
            .map(|t| t.offset + t.len())
            .max()
            .unwrap_or_default()
    })
}
impl Mixer {
    pub fn new(tracks: Project) -> Self {
        let end = mix_end(&tracks);
        Self {
            files: (0..tracks.len()).map(|_| None).collect(),
            tracks,
            pos: 0,
            end,
            buf: vec![],
            bed: vec![],
            envelope: 0.,
        }
    }
    pub fn update_gains(&mut self, gains: impl Iterator<Item = f32>) {
        for (track, gain) in self.tracks.iter_mut().zip(gains) {
            track.gain = gain;
        }
    }
    pub fn read(&mut self, out: &mut [f32]) -> R<usize> {
        let n = (self.end.saturating_sub(self.pos) as usize).min(out.len() / 2);
        out.fill(0.);
        self.buf.resize(n * 8, 0);
        self.bed.resize(n * 2, 0.);
        self.bed.fill(0.);
        let mut duck = false;
        for (t, slot) in self.tracks.iter().zip(&mut self.files) {
            let len = t.len();
            if t.mute || len == 0 || self.pos + n as u64 <= t.offset {
                continue;
            }
            let mut i = t.offset.saturating_sub(self.pos) as usize * 2;
            let mut start = self.pos.saturating_sub(t.offset);
            let target = if t.background && t.duck {
                duck = true;
                &mut self.bed[..]
            } else {
                &mut out[..]
            };
            while i < n * 2 {
                if t.background {
                    start %= len
                } else if start >= len {
                    break;
                }
                let end = (start + n as u64 - (i / 2) as u64).min(len);
                for c in t.slice(start, end) {
                    if slot.as_ref().is_none_or(|(p, _)| *p != c.path) {
                        *slot = Some((c.path.clone(), File::open(c.path)?))
                    }
                    let f = &mut slot.as_mut().unwrap().1;
                    f.seek(SeekFrom::Start(c.start * 8))?;
                    let bytes = &mut self.buf[..c.len as usize * 8];
                    f.read_exact(bytes)?;
                    for s in bytes.as_chunks::<4>().0.iter() {
                        target[i] += t.gain * f32::from_le_bytes(*s);
                        i += 1;
                    }
                }
                start = end;
            }
        }
        if duck {
            for (voice, music) in out[..n * 2]
                .as_chunks_mut::<2>()
                .0
                .iter_mut()
                .zip(self.bed.as_chunks::<2>().0)
            {
                let peak = voice[0].abs().max(voice[1].abs());
                self.envelope = peak.max(self.envelope * 0.9999);
                let scale = 1. - 0.78 * ((self.envelope - 0.015) / 0.12).clamp(0., 1.);
                for j in 0..2 {
                    voice[j] += music[j] * scale
                }
            }
        }
        self.pos += n as u64;
        Ok(n)
    }
}
pub fn render(p: Project, path: &Path) -> R<f32> {
    let mut mix = Mixer::new(p);
    let mut f = io::BufWriter::new(File::create(path)?);
    let mut peak = 0f32;
    let mut buf = vec![0.; 16384];
    loop {
        let n = mix.read(&mut buf)?;
        if n == 0 {
            break;
        }
        for s in &buf[..2 * n] {
            peak = peak.max(s.abs());
            f.write_all(&s.to_le_bytes())?
        }
    }
    f.flush()?;
    Ok(peak)
}
pub fn ff() -> Command {
    let exe = std::env::current_exe()
        .unwrap()
        .with_file_name("ffmpeg.exe");
    let mut c = Command::new(if exe.exists() {
        exe
    } else {
        "ffmpeg.exe".into()
    });
    c.creation_flags(0x08000000).args([
        "-nostdin",
        "-v",
        "error",
        "-y",
        "-protocol_whitelist",
        "file",
        "-filter_threads",
        "2",
    ]);
    c
}
pub fn raw(c: &mut Command) -> &mut Command {
    c.args(["-f", "f32le", "-ar", "48000", "-ac", "2"])
}
pub fn run(c: &mut Command) -> R<()> {
    let o = c.output()?;
    if o.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(
            String::from_utf8_lossy(&o.stderr)
                .chars()
                .take(400)
                .collect::<String>(),
        ))
    }
}
pub fn import(path: &Path) -> R<Track> {
    let dest = fresh();
    let mut c = ff();
    c.arg("-i").arg(path).args(["-map", "0:a:0", "-vn"]);
    run(raw(&mut c).arg(&dest))?;
    Track::new(
        dest,
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into(),
    )
}
pub struct Temp(pub PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
pub fn export(p: Project, path: &Path) -> R<()> {
    let tmp = Temp(fresh());
    render(p, &tmp.0)?;
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let mut c = ff();
    raw(&mut c).arg("-i").arg(&tmp.0);
    match ext.as_str() {
        "wav" => {
            c.args(["-c:a", "pcm_f32le", "-rf64", "auto"]);
        }
        "ogg" => {
            c.args(["-c:a", "libvorbis", "-q:a", "6"]);
        }
        "mp3" | "aac" | "m4a" => {
            c.args(["-b:a", "192k"]);
        }
        "flac" => (),
        _ => return Err(io::Error::other("Unsupported extension")),
    }
    let dest = Temp(path.with_file_name(format!(
        ".voice-{}.{}",
        fresh().file_stem().unwrap().to_string_lossy(),
        ext
    )));
    run(c.arg(&dest.0))?;
    fs::rename(&dest.0, path)
}
pub fn save(p: &Project, path: &Path) -> R<()> {
    let temp = Temp(path.with_file_name(fresh().with_extension("ve-tmp").file_name().unwrap()));
    fs::write(&temp.0, serde_json::to_vec(p)?)?;
    fs::rename(&temp.0, path)
}
pub fn load(path: &Path) -> R<Project> {
    let p: Project = serde_json::from_slice(&fs::read(path)?)?;
    for t in &p {
        for c in &t.clips {
            if c.path.parent() != Some(dir().as_path())
                || c.path.extension().is_none_or(|e| e != "raw")
                || c.start.saturating_add(c.len) > c.path.metadata()?.len() / 8
            {
                return Err(io::Error::other("Invalid project media"));
            }
        }
        if t.offset > RATE * 86400 || !(0.0..=4.).contains(&t.gain) {
            return Err(io::Error::other("Invalid mix"));
        }
    }
    Ok(p)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn music_follows_voice() -> R<()> {
        fs::create_dir_all(dir())?;
        let file = Temp(fresh());
        fs::write(
            &file.0,
            [1f32, 1., 2., 2., 3., 3., 4., 4., 5., 5.]
                .map(f32::to_le_bytes)
                .concat(),
        )?;
        let voice = Track::new(file.0.clone(), "speech".into())?;
        let mut music = voice.region(0, 2);
        music.background = true;
        music.gain = 0.25;
        music.offset = 1;
        let mut mix = Mixer::new(vec![music.clone(), voice.clone()]);
        let mut buf = [0.; 10];
        mix.read(&mut buf[..4])?;
        mix.read(&mut buf[4..])?;
        assert_eq!(buf, [1., 1., 2.25, 2.25, 3.5, 3.5, 4.25, 4.25, 5.5, 5.5]);
        assert_eq!(mix.end, 5);
        music.duck = true;
        let mut auto = Mixer::new(vec![voice.clone(), music]);
        auto.read(&mut buf)?;
        assert!((buf[2] - 2.055).abs() < 0.0001);
        let mut long = voice.clone();
        long.background = true;
        assert_eq!(Mixer::new(vec![voice.region(0, 2), long]).end, 2);
        Ok(())
    }
    #[test]
    fn splice_and_mix() -> R<()> {
        fs::create_dir_all(dir())?;
        let file = Temp(fresh());
        fs::write(
            &file.0,
            [1f32, 2., 3., 4., 5., 6.].map(f32::to_le_bytes).concat(),
        )?;
        let mut t = Track::new(file.0.clone(), "test".into())?;
        let c = t.slice(2, 3);
        t.splice(1, 2, &c);
        let mut b = t.clone();
        b.offset = 1;
        b.gain = 0.5;
        let mut out = [0.; 8];
        Mixer::new(vec![t, b]).read(&mut out)?;
        assert_eq!(out, [1., 2., 5.5, 7., 7.5, 9., 2.5, 3.]);
        Ok(())
    }
}
