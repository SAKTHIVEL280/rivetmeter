# RivetMeter

**Record an application. Change one thing. Compare the result.**

A free, local Rust desktop performance lab for Windows. RivetMeter captures a running process (optionally its descendants) and lets you compare two recorded workloads without sending your data anywhere.

**[Download the free Windows x64 preview (4.26 MB)](https://github.com/SAKTHIVEL280/rivetmeter/releases/download/v0.1.0/RivetMeter-0.1.0-windows-x64.zip)** · [Release notes and checksums](https://github.com/SAKTHIVEL280/rivetmeter/releases/tag/v0.1.0) · [Windows CI](https://github.com/SAKTHIVEL280/rivetmeter/actions/runs/51292187564)

Extract the ZIP and run `rivetmeter.exe` on a compatible Direct3D 12 Windows x64 PC. This is an unsigned preview, not a production-ready build; review the verification notes below.

![RivetMeter comparison screen](docs/screenshots/compare-light.png)

*Actual application rendered by Windows CI using illustrative sample data; not a performance claim.* [Capture view](docs/screenshots/capture.png) · [Recordings view](docs/screenshots/recordings.png)

### Scoop (experimental)

If you already use [Scoop](https://scoop.sh/), the project provides a self-hosted manifest for the same ZIP:

```powershell
scoop install https://raw.githubusercontent.com/SAKTHIVEL280/rivetmeter/main/bucket/rivetmeter.json
````

Manifest schema, archive checksum and executable path verified. Windows installation through Scoop has not yet been tested; this is not an official Scoop bucket listing.

## What you can do

- Record CPU share of total logical CPU capacity, process working-set memory, and process I/O at 0.5–10 second intervals.
- Add an optional local Windows Performance Counter (English PDH path, e.g. `\Memory\Available MBytes`).
- Save recordings as JSON, reopen them from the local library, export CSV, and compare sample means, nearest-rank p95, and timelines.
- See compatibility warnings for different machine configurations, process names, sampling intervals, durations, counter paths, and missing readings.

## Quick start

1. Open RivetMeter and select the running application under **Running processes**.
2. Choose a run name, recording duration and interval. Enable child processes for multi-process apps.
3. Start recording, then perform a defined workload. Stop or let the timer finish and save the run.
4. Change only the thing you want to test, repeat the workload, and save its recording.
5. Open **Compare** and choose your baseline and candidate.

By default, Windows recordings are in `%LOCALAPPDATA%\RivetMeter\recordings`. You can change the folder in **Recordings**. Saving never overwrites an existing recording. No administrative privileges are normally needed.

## What these metrics mean

CPU measures observed process CPU share normalized by logical CPUs. Memory is summed working set, **not private memory**; shared memory may be counted more than once. Windows I/O is transfer bytes from GetProcessIoCounters, not physical disk traffic; Linux uses procfs disk I/O bytes. Missing permissions and counter resets are represented as missing values, not zeros. Process selection uses PID and OS-reported start time (seconds-resolution). Exited or reparented descendants may be absent. Membership changes create gaps in CPU/I/O. Custom PDH counters are local only and can use different units. This is not a profiler or a guarantee of causality; compare runs on the same PC under comparable load. Record longer and repeat several times before drawing conclusions.

## Build from source

Install stable Rust from [rustup.rs](https://rustup.rs/), and Visual Studio Build Tools with the C++ workload on Windows; no paid services are required.

```sh
cargo build --release --locked
cargo test --locked --all-targets
```

The Windows executable is `target/release/rivetmeter.exe`. Windows uses a native Direct3D 12 renderer (through wgpu); Linux uses X11/Wayland and OpenGL. A compatible Direct3D 12 adapter is required for Windows. Windows is the first-release target.

## Privacy and release status

RivetMeter has no accounts, telemetry, network service, driver or background daemon. It does not terminate, modify, or elevate processes. A recording may contain the selected application name, OS characteristics and timing data; review before sharing. The first public builds will be clearly identified as previews until Windows desktop usage has been verified. Unsigned builds can trigger Windows reputation warnings; do not bypass security warnings for an unverified download. Compare checksums with the release assets.

See [design notes](docs/DESIGN.md) and [testing notes](docs/TESTING.md).

MIT license.

### Typography

IBM Plex Sans and DM Mono are bundled under the SIL Open Font License 1.1. See [Plex license](assets/fonts/Plex-OFL.txt) and [DM Mono license](assets/fonts/DMMono-OFL.txt).

The visual audit uses [Unslop](https://github.com/heydamir/unslop) by Damir Sokolovsky (CC BY 4.0); see [design review](docs/UNSLOP.md).
