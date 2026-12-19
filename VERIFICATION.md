# Voice Editor 0.1.0 verification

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
