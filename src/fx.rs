use crate::audio::*;
pub const NAMES: [(&str, &str); 21] = [
    ("Noise removal", "حذف نویز"),
    ("Equalizer", "اکولایزر"),
    ("Compressor", "کمپرسور"),
    ("Normalize", "نرمال‌سازی"),
    ("Fade in", "افزایش تدریجی"),
    ("Fade out", "کاهش تدریجی"),
    ("Reverb", "طنین"),
    ("Deep voice", "صدای بم"),
    ("High voice", "صدای زیر"),
    ("Pitch shift", "تغییر گام"),
    ("Bass boost", "تقویت بم"),
    ("Speed", "سرعت و مدت"),
    ("Volume", "بلندی صدا"),
    ("Limiter", "محدودکننده"),
    ("Echo", "پژواک"),
    ("Remove silence", "حذف سکوت"),
    ("Reverse", "معکوس"),
    ("Robot", "ربات"),
    ("Telephone", "تلفن"),
    ("Radio", "رادیو"),
    ("Tempo", "تمپو"),
];
pub fn apply(t: &Track, id: usize, level: u32, eq: [i32; 3]) -> R<Track> {
    let tmp = Temp(fresh());
    let peak = render(vec![t.clone()], &tmp.0)?;
    let x = level as f64 / 100.;
    let ratio = 2f64.powf(x * 2. - 1.);
    let filter=match id{
0=>format!("afftdn=nr={}:nf=-40:tn=1",1.+x*35.),
1=>format!("bass=f=180:g={},equalizer=f=1200:t=q:w=1:g={},treble=f=6000:g={}",eq[0] as f64*x,eq[1] as f64*x,eq[2] as f64*x),
2=>format!("acompressor=threshold={}:ratio={}:attack=10:release=120",0.5-x*0.46,1.+x*11.),
3=>format!("volume={}",(0.1+0.89*x)/peak.max(1e-10) as f64),
4=>format!("afade=t=in:ns={}",(t.len() as f64*x).max(1.) as u64),
5=>{let n=(t.len() as f64*x).max(1.) as u64;format!("afade=t=out:ss={}:ns={}",t.len()-n,n)},
6|14=>{let delays=if id==6{"23|37|53|67|89|113|151|179"}else{"260|520|780"};
let taps=delays.split('|').enumerate().map(|(i,_)|(x*if id==6{0.22}else{0.6}*0.75f64.powi(i as i32)).to_string()).collect::<Vec<_>>().join("|");format!("aecho=1:{}:{delays}:{taps}",1.-0.35*x)},
7..=9=>{let semis=match id{7=>-12.*x,8=>12.*x,_=>24.*x-12.};
format!("apad=pad_dur=0.25,rubberband=pitch={}:pitchq=quality",2f64.powf(semis/12.))},
10=>format!("bass=g={}:f=140",18.*x),
11=>format!("asetrate={},aresample=48000",(48000.*ratio).round()),
12=>format!("volume={}dB",48.*x-24.),
13=>format!("alimiter=limit={}:level=false:latency=true",1.-0.9*x),
15=>format!("silenceremove=start_periods=1:start_duration=0.02:start_threshold={0}dB:stop_periods=-1:stop_duration=0.25:stop_threshold={0}dB:stop_silence=0.05",-70.+45.*x),
16=>return reverse(t,x as f32),
17=>format!("tremolo=f=75:d={}",x.max(0.01)),
18=>format!("highpass=f={},lowpass=f={}",30.+400.*x,18000.-15100.*x),
19=>format!("highpass=f={},lowpass=f={},volume={},asoftclip=type=tanh",50.+200.*x,18000.-12800.*x,1.+4.*x),
20=>format!("rubberband=tempo={ratio}"),
_=>return Err(std::io::Error::other("Unknown effect"))};
    let filter = if matches!(id, 11 | 15 | 20) {
        filter
    } else {
        format!(
            "{filter},apad=whole_len={},atrim=end_sample={}",
            t.len(),
            t.len()
        )
    };
    let out = fresh();
    let mut c = ff();
    raw(&mut c).arg("-i").arg(&tmp.0).arg("-af").arg(filter);
    run(raw(&mut c).arg(&out))?;

    Track::new(out, t.name.clone())
}
fn reverse(t: &Track, x: f32) -> R<Track> {
    use std::io::Write;
    let path = fresh();
    let mut w = std::io::BufWriter::new(std::fs::File::create(&path)?);
    let mut m = Mixer::new(vec![t.clone()]);
    let mut a = vec![0.; 8192];
    let mut b = a.clone();
    let mut pos = 0;
    while pos < t.len() {
        m.pos = pos;
        let n = m.read(&mut a)?;
        m.pos = t.len() - pos - n as u64;
        m.read(&mut b[..n * 2])?;
        for i in 0..n {
            for ch in 0..2 {
                w.write_all(
                    &(a[i * 2 + ch] * (1. - x) + b[(n - i - 1) * 2 + ch] * x).to_le_bytes(),
                )?
            }
        }
        pos += n as u64;
    }
    w.flush()?;
    Track::new(path, t.name.clone())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn effects() -> R<()> {
        std::fs::create_dir_all(dir())?;
        let f = Temp(fresh());
        let mut c = ff();
        c.args(["-f", "lavfi", "-i", "sine=frequency=440:duration=2"]);
        run(raw(&mut c).arg(&f.0))?;
        let t = Track::new(f.0.clone(), "test".into())?;
        for i in 0..NAMES.len() {
            let mut edited = t.clone();
            let part = apply(&t.region(12000, 84000), i, 75, [5, -2, 3])
                .unwrap_or_else(|e| panic!("fx {i}: {e}"));
            let _out = Temp(part.clips[0].path.clone());
            edited.splice(12000, 84000, &part.clips);
            assert_eq!(edited.slice(0, 12000), t.slice(0, 12000));
            assert_eq!(
                edited.slice(edited.len() - 12000, edited.len()),
                t.slice(84000, 96000)
            );
            if !matches!(i, 11 | 15 | 20) {
                assert_eq!(edited.len(), t.len());
            }
            if i == 9 {
                let mut buf = vec![0.; 96000];
                let mut mix = Mixer::new(vec![part]);
                mix.pos = 12000;
                mix.read(&mut buf)?;
                let crossings = buf
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|p| p[0])
                    .collect::<Vec<_>>()
                    .windows(2)
                    .filter(|s| s[0] < 0. && s[1] >= 0.)
                    .count();
                assert!((610..635).contains(&crossings), "{crossings}");
            }
        }
        Ok(())
    }
}
