# Voice Editor

**Version 0.2.1** · Windows 10/11 x64 · Rust · Offline audio processing

ویرایشگر صوتی سبک برای ویندوز با نمایش موج و طیف، ضبط، ویرایش چندترک، افکت‌های قابل تنظیم، موسیقی پس‌زمینه و رابط فارسی و انگلیسی.

Offline native Rust audio editor for Windows 10/11 x64. The UI uses Win32/GDI and the default Windows audio devices via WinMM. FFmpeg runs as a separate local process. No network service is required.

## شروع سریع

نصب‌کننده را اجرا کنید یا فایل اجرایی را همراه با ffmpeg.exe در یک پوشه نگه دارید. برای فارسی کردن رابط، دکمهٔ «فارسی» را بزنید. فایل صوتی را روی پنجره رها کنید. برای بم کردن بخشی از صدا، روی موج بکشید و از منوی افکت‌ها «صدای بم» را انتخاب کنید. شدت را تنظیم کنید، پیش‌شنیدن را بزنید و پس از توقف پخش، «اعمال» را انتخاب کنید. اگر انتخابی ندارید، افکت به کل ترک اعمال می‌شود.

ذخیرهٔ پروژه با خروجی صوتی فرق دارد. پروژه به فایل‌های محلی برنامه وابسته است. برای جابه‌جایی صدا از «خروجی» و برای ترکیب ترک‌ها از «خروجی میکس» استفاده کنید.

## موسیقی پس‌زمینه

بعد از باز کردن صدا، «+ موسیقی» یا Ctrl+B را بزنید. ترک جدید با بلندی ۲۵ درصد انتخاب می‌شود. از نوار پایین موج برای تنظیم بلندی، تأخیر و قطع صدا استفاده کنید. «کاهش خودکار» هنگام صحبت، موسیقی را آرام‌تر می‌کند. «پخش میکس» نتیجه را پخش می‌کند و «خروجی میکس» آن را در فایل صوتی ذخیره می‌کند. «خروجی» فقط ترک انتخاب‌شده را ذخیره می‌کند.

## Background music in 0.2.0

Use + Music or Ctrl+B to import a background track. It starts at 25% gain with Auto duck enabled. Switch an existing track with Background. Switching roles resets gain to 25% for background or 100% for foreground. Play mix and Export mix loop or trim the music to the longest unmuted foreground track, respecting delays. With only music enabled the longest audible track sets the duration. Auto duck responds to peaks in the other audible tracks, including sounds other than speech. Project files retain these settings. Earlier projects open as foreground tracks.

## Editing

- Drop one or more files, or use Ctrl+O. WAV, MP3, FLAC, OGG, AAC and M4A can be opened and exported. Export uses the active track. Mix → Export mix includes all unmuted tracks with individual gain and start delay. Reduce gain if the sum clips. The top volume slider affects monitoring only.
- Click for a cursor, drag to select, and use Ctrl+A/X/C/V, Delete, Ctrl+Z/Y. Append next track copies the following track to the current end, wrapping at the last track. History holds 60 changes per session.
- Space plays or pauses, Esc stops, R records into a new track. Use M to audition the mix, S for the spectrum, +/− to zoom, 0 to fit. Drag the lower overview to pan. The mouse wheel scrolls the sidebar or zooms the waveform.
- Choose any effect and adjust its amount. Preview renders the chosen range before playing. Stop playback before applying. Click the scope button to switch between selection and entire file. Deep and High shift up to an octave. Pitch shift spans approximately ±12 semitones. Speed changes pitch, Tempo preserves it. EQ uses three bands scaled by the amount. Normalize targets a fraction of full scale. Reverse blends backward and forward audio. Noise removal uses adaptive FFT denoising. Reverb uses a short multitap echo. Tails stop at the selection boundary. Speed, tempo and silence removal can change duration.

## Fonts

The interface embeds Vazirmatn 33.003 (Regular and SemiBold) for both Persian and Latin text, so labels do not depend on fonts installed on the system. Icons use Segoe MDL2 Assets included with Windows 10/11. Vazirmatn is licensed under the SIL Open Font License 1.1; see `assets/fonts/Vazirmatn-OFL.txt`.

## Storage and recovery

Ctrl+S saves a local .ve project. File → Open project restores it. The last session automatically reopens on startup. The original source is unchanged unless explicitly overwritten on export. Projects reference immutable stereo 48 kHz float32 media in `%LOCALAPPDATA%\VoiceEditor`. Back up this directory with the project. Removing it breaks project links. Rendered edits and closed tracks may retain files there. Allow about 1.38 GB per hour of decoded audio and additional disk space for renders and exports. Use one instance per session. Undo history and the clipboard are session-only.

## Build and tests

Use stable Rust for x86_64-pc-windows-gnu with MSYS2 UCRT64 gcc and windres on PATH. The packaging script expects Inno Setup 6 and the Gyan full FFmpeg layout with Rubber Band and LICENSE.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
pwsh -File smoke.ps1
pwsh -File package.ps1
```

The optional `cargo test devices -- --ignored` opens the default output with silence, captures a brief microphone sample and removes the sample after success. The smoke script creates an isolated project under target and measures the main process. Build outputs in dist include the portable executable, its FFmpeg companion and the per-user offline installer.

Bundled FFmpeg 8.1.2 full build from www.gyan.dev is supplied unchanged with FFmpeg-LICENSE.txt. See https://www.gyan.dev/ffmpeg/builds/ and https://ffmpeg.org/releases/ for upstream build details and sources. Review corresponding-source requirements for the complete third-party build before public redistribution.
