# M1 performance protocol

**No gate has passed under this protocol yet.** All previous debug, dev and test-profile numbers (including the hosted and simulated million-row window tests, idle control and selection probe) are non-evidence. The earlier single release runs also lacked controls. Supersede them only with the following measurements. Do not infer a pass from a missing sample.

## Run conditions

Use release binaries only on one otherwise idle Windows desktop. Record commit, Rust version, CPU, RAM, Windows and Explorer versions, display Hz, power plan, disk, NTFS settings and executable versions. The [File Pilot release](https://filepilot.tech/) listed on 2026-12-20 is beta 0.8.5. Verify the installed executable before running.

Create a dedicated NTFS VHDX with a stable drive letter. Generate and verify fixtures before measurement. Record the exact fixture root and the temporary Microsoft Defender exclusion for that directory only, verify it with Get-MpPreference and remove only the added exclusion afterward. Never exclude the executables or disable Defender. Close handles and dismount and remount the VHDX before **each** cold run. This clears volume state, not necessarily host disk caches. For warm runs prime the same workload once immediately before timing. Do not include setup, priming or cleanup.

For each fixture and cache state alternate application order (forward then reverse) for at least 30 valid runs per application. Keep raw samples, failures and rejected runs. Repeat incomplete blocks. Report median and interquartile range (Q1 to Q3) across runs separately for cold and warm. Never pool individual keystrokes as independent runs.

## Display

Build Bob with cargo build --locked --release -p bob. Compile tools/null.c with cl /O2 tools/null.c user32.lib gdi32.lib /link /subsystem:windows. Run tools/selection.ps1 with -Folder, -Bob, -FilePilot, -NullApp, -Vhdx and -Hz pointing to the 10k fixture, executables, dedicated disk and measured refresh rate. It alternates order, remounts before cold runs, primes each warm run, saves raw samples to selection-raw.csv and reports paired deltas. Use a fresh output directory. Keep geometry, focus and display identical.

The native control flips pixels on WM_KEYDOWN. Measure all four using SelectionProbe, 100 alternating arrows per run, dispatch through 90% strip change, including GDI capture but excluding hardware input and scanout. Subtract the paired control median and nearest-rank p99 from each app's corresponding statistic. Report the floor, raw values and signed deltas for Bob, Explorer and File Pilot. Bob's median p99 delta must be strictly below File Pilot's and below 1000 / Hz ms in each cache state.

For scrolling capture PresentMon displayed frame intervals for the target window's process and swap chain during identical continuous scroll input. Exclude startup and stationary periods. Report dropped frames and maximum as well as quartiles. No interval may exceed 1000 / Hz ms. Never use GDI for frame times.

## Engine and idle

Compare Win32 and std on identical verified names and metadata at 1, 10, 100, 1k, 10k, 100k and 1M entries plus a deep Unicode path. Win32 median must be no slower at each of the first three sizes. Report enumeration, model allocation and index sort separately plus total and retained bytes per row before and after (target at most 80). Include reserved capacities. At 1M time a cancellable background search for 東京 through result collection (under 20 ms). Verify 10,000 matches.

Set BOB_TRACE=1 and redirect stderr. After settling, capture 30 seconds without input separately focused, fully covered and minimized. Count render spans inside each interval, record per-thread CPU deltas and correlate Windows event tracing (ETW) timer and context-switch stacks by thread ID with the release idle_control example. Close normally to flush. Require zero CPU and no timer wakeups. Document attribution in ADR 0002.

## Reproduction and status

Build bob-bench with cargo build --locked --release -p bob-bench. On the mounted disk run target/release/bob-bench.exe prepare S:\bob-bench-fixtures once. Use tools/engine.ps1 -Vhdx D:\scratch.vhdx -Root S:\bob-bench-fixtures from the repository root in an elevated PowerShell session after verifying the exclusion. The script expects an exclusively owned, already mounted image. It writes engine-raw.csv and prints quartiles. Enumeration includes the legacy backend Entry allocations. Allocation measures packing those entries into pages. Sorting includes the unfiltered index and inverse positions. Total is the sum of these stages. Verification is outside timing. Capacity figures distinguish legacy rows, packed pages and pages with both indexes. They exclude allocator overhead.

The benchmark copy of [File Pilot](https://filepilot.tech/download) was downloaded to target/FPilot-latest.exe and verified as version 0.8.5.0 with a valid Authenticode signature. The existing installation was left intact. Hyper-V access was denied, Defender exclusions were unreadable and PresentMon was absent from PATH. All controlled results remain pending. See [live and throughput tests](WINDOWS-TESTS.md).
