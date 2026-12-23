# RivetMeter (working name)

A native, local-first performance recorder for developers and power users. The key workflow is not another live Task Manager: choose an application, record a reproducible workload, and compare two recordings on the same machine. No network services, accounts, telemetry, admin access by default, or system modifications.

## First release scope
- Discover running processes, select a PID plus its start time, include descendants optionally. Guard against PID recycling using the OS-reported start time (seconds resolution). Use OS-reported counters. Report CPU as share of total logical CPU capacity; memory as resident/working-set bytes, not private bytes. I/O from cumulative per-process counters (Windows transfer bytes, Linux procfs disk bytes); absent/historical values must not be fabricated.
- Timed capture, actual monotonic elapsed time, capped sample count and retention, manual save; explicit process exit and gaps. Sampling off the UI thread, UI receives bounded updates. Compare using distribution statistics with direction and compatibility warnings (different duration/host/interval/config). No unsupported "faster" claims or automatic benchmark verdict.
- Versioned local JSON, bounded import, CSV export, no sensitive command lines or process paths by default. No overwrite of original recordings. No hidden storage or upload.
- High-contrast calm native UI: live capture, recordings, compare; focus on metrics, no decorative dashboard clutter. Keyboard accessibility, low-motion and light/dark options. Eframe/egui native renderer (Direct3D 12 on Windows, OpenGL on Linux), no WebView. Linux is useful for local development but Windows is the release target. An optional single local English Windows PDH counter is included; remote paths and wildcard instances are refused.

## Release gates
1. Unit tests for metrics, missing values, percentiles, malformed imports and comparison. Live sampling integration test with known workload; startup/record/export/import/compare flow in GUI.
2. Windows x64 MSVC CI: cargo fmt/check/clippy/test/build, exercise real Windows sampling, GUI launch smoke check, archive binary with checksum, license and tested limitations. Windows UI/manual QA still required to call stable. Leave public distribution gated on tests; label early release honestly.
3. Verify exact committed code and release file hashes; no credentials, personal logs or company process names. GitHub public release only after checks; optional free catalog submissions once live. Do not claim notarization/signing or broad performance gains.
