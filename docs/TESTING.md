# Verification plan

- Linux: cargo fmt, clippy, tests (core data, real sampling and worker round-trip, headless egui layout checks).
- Windows: cross-target typecheck on Linux, then run the GitHub Actions Windows workflow. The Windows tests include actual process sampling, a real local PDH memory counter, and a GUI process startup smoke test.
- Before calling a build stable: open it on a real Windows 10/11 desktop, select a normal user-owned process, collect two captures, check the units against Windows Task Manager and PerfMon, compare and export, retest close/save/invalid path handling, inspect light/dark/narrow window, measure idle CPU/RAM and sampling overhead.
- Run a workload with short-lived descendants and permission-denied processes. Confirm missing values are visibly missing and the app does not silently claim success.
- Record the Windows version and executable SHA-256 with actual test results. A compile check, headless layout test and successful launch are not substitutes for interactive validation.

## Verification results, 2026-12-23

- Windows CI, commit `3e3e015`, [run 51231330893](https://github.com/SAKTHIVEL280/rivetmeter/actions/runs/51231330893): 13 tests and native release build passed. Launch smoke test exited with code 1; no diagnostic was captured, and review screenshots and packaging were skipped.
- Unslop design, commit `e1d2b6f`: Linux 14 tests, formatting, Clippy and Windows x64 MSVC cross-target Clippy passed. No Windows GUI launch was verified on this revision.
- Diagnostic branch: opt-in startup error file and process output collection in Windows CI; screenshot rendering attempted independently of the launch smoke result. Packaging remains gated on successful tests, build, and smoke test. [Run 51286194815](https://github.com/SAKTHIVEL280/rivetmeter/actions/runs/51286194815) passed 15 native Windows tests, formatting, Clippy and release compilation, but both GUI launches failed with `egui_glow requires opengl 2.0+`. No release package was produced.
- Windows renderer change: use Direct3D 12 via wgpu with low-power adapter preference, preserving Linux OpenGL. The lockfile resolves `gpu-allocator 0.27.0` to `windows 0.58.0` (matching `wgpu-hal 24.0.4`), instead of the incompatible 0.57.0 selection. Keep locked builds. Validate on the runner and actual Windows devices; assess idle and sampling overhead.
- Interactive QA remains required at 1366 × 768 / 125% scaling and 1920 × 1080 / 100%. The minimum height is now 480 logical points (was 680). The central view scrolls vertically. Verify capture Start, Save and Export are reachable with mouse and keyboard. Record actual behavior; do not treat a screenshot or six-second process survival as proof of usable operation.
