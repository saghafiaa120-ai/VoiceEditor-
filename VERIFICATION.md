# Voice Editor 0.2.0 verification

Eight tests passed including device capture, background loop and trim, automatic attenuation, project recovery, mixed WAV export and native hit testing at 1004×650, 1360×800 and 1920×1400 in both languages. Formatting and strict Clippy passed.

The x64 Release executable passed smoke.ps1 with a 40-second WAV at 1360×800. Main process working set measured 9.5 MiB idle and 16.3 MiB peak. Four seconds of muted playback averaged 10.31% of one core. The test excluded FFmpeg and exercised selection, denoising, undo, redo, zoom, background role switching and automatic attenuation. The runner now sets the thread DPI context and measures the client area to avoid virtualized clicks on scaled displays. Older CPU measurements below are not comparable. Native dialogs and every menu item have not been manually verified.

Installer SHA-256 `06352AE02730D1C6D59BA1D88F42A97BAA558664535E3604D8778735668066DC`. Installation and removal checks below apply only to 0.1.0.

## Voice Editor 0.1.0 verification

Tested locally on Windows x64 with the GNU Rust toolchain, FFmpeg 8.1.2 full and Inno Setup 6.

| Source duration | Idle working set | Peak working set | Playback CPU, one core | GDI objects after 35 zoom cycles |
| --- | ---: | ---: | ---: | ---: |
| 40 seconds | 9.0 MiB | 13.7 MiB | 4.21% | 13 |
| 10 minutes | 9.2 MiB | 13.6 MiB | 6.53% | 13 |

These are single runs of smoke.ps1 on the main process only. CPU is process time divided by wall time over four seconds of muted playback. The window was positioned offscreen. The test selects a region of a generated WAV, toggles the spectrum, applies denoising, uses undo/redo and zooms repeatedly. The longer run used `-Seconds 600` and 230,400,000 bytes of decoded media before edits. FFmpeg subprocess memory, system cache and GPU memory are excluded. Results are not a guarantee for other hardware or projects.

- Formatting, Clippy with warnings denied and six Rust tests including the optional Windows device test passed. Tests cover FFT, splice and mix samples, 21 effects, selection boundaries, pitch frequency, duration, six codec round trips, local project recovery, native rendering, playback, preview and capture.
- The x64 installer was installed silently in a fresh test directory. Both installed executable hashes matched the release files. Uninstall exited successfully and removed the executable.
- Installer SHA-256 `3979CBC2A3D1F17700D17269DC29DE57E7210C60459F309349BD253F3C72F536`.
- Windows 10 and 11 on separate 4 GB machines, long-duration leak testing, every native menu and dialog interaction, subjective audio quality and uninterrupted playback across hardware remain unverified. The installer is unsigned.
