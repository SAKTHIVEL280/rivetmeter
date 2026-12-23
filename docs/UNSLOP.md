# RivetMeter: visual direction and review

Method adapted from [Unslop](https://github.com/heydamir/unslop) by Damir Sokolovsky (@heydamir), CC BY 4.0. Applied to native Rust/egui instead of web CSS.

## Audit of the previous design

- Saturated blue selection/background accents competed with the measurement traces.
- Every region was a separate rounded rectangle, including four identical comparison cards.
- Default chart grid and twin equally sized plots did not indicate which reading mattered.
- Large heavy headings and all-caps labels resembled a stock web dashboard.
- Process buttons centered names rather than aligning the process and memory columns.
- Capture and comparison details could disappear beyond the initial viewport.
- Empty library had no meaningful focal point; the folder field occupied a disproportionate amount of the screen.
- Branding was a square app icon with a generic waveform; capture state and comparison markers were inconsistent.

Heavy structural/template slop. Full nine-pass treatment.

## Direction

- Product: record a desktop application's resource use over a repeatable workload, then inspect the difference between two runs.
- Character: exact, observant, steady.
- World: an instrument on a bench, with a graphite enclosure, etched ruler and amber trace.
- Moments: one large time-domain trace with measured ticks and a movable probe; a disciplined measurement ledger below it.
- Signature: a small amber last-sample marker and elapsed-time ruler that carry meaning in every trace.

## Application

1. Spacing: 4 point grid, compact process and recording rows, consistent labels and 24 point page edges.
2. Color: neutral graphite/light graphite. Amber indicates the selected trace. Baseline is a quiet neutral. No positive/negative color judgment for resource changes.
3. Icons: remove decorative tile; a single flat two-stroke mark; textual controls.
4. Copy: sentence case, direct actionable messages, units and sample timing explicit.
5. Type: IBM Plex Sans regular for text, DM Mono for measurements and ruler ticks. Hierarchy by size, not bold.
6. Layout: capture setup and targets in a compact rail alongside the dominant trace. Compare with A/B selection, a single trace and measurement ledger. Library with selected recording details.
7. Details: contextual actions, stable horizontal rows, exact labels, chart probe and missing-data gaps.
8. Visuals: actual measurements are the visual. No generated imagery or ornamental charts.
9. Motion: immediate pointer feedback and static UI; data updates only with samples. No loops, bounce, shimmer or visual effects unrelated to recording.

The review images use clearly marked synthetic fixtures rendered by the same native UI. They are not proof of Windows runtime compatibility.
