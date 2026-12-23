# Verification plan

- Linux: cargo fmt, clippy, tests (core data, real sampling and worker round-trip, headless egui layout checks).
- Windows: cross-target typecheck on Linux, then run the GitHub Actions Windows workflow. The Windows tests include actual process sampling, a real local PDH memory counter, and a GUI process startup smoke test.
- Before calling a build stable: open it on a real Windows 10/11 desktop, select a normal user-owned process, collect two captures, check the units against Windows Task Manager and PerfMon, compare and export, retest close/save/invalid path handling, inspect light/dark/narrow window, measure idle CPU/RAM and sampling overhead.
- Run a workload with short-lived descendants and permission-denied processes. Confirm missing values are visibly missing and the app does not silently claim success.
- Record the Windows version and executable SHA-256 with actual test results. A compile check, headless layout test and successful launch are not substitutes for interactive validation.

## Verified 2026-12-23

- Linux: 12 tests passed (11 integration tests, one UI rendering test). Formatting and Clippy with warnings denied pass.
- Windows GNU x64: all targets type-checked via Clippy with warnings denied; no Windows execution yet. The Linux VM has no Windows linker libraries or Windows desktop. GitHub Windows CI and interactive verification remain pending.
