# M1 performance protocol

**M1 remains open.** The million-row storage and filter measurements met their numerical targets. Small-folder enumeration and idle CPU failed. Selection, scroll and copy comparisons are incomplete. All previous debug, dev and test-profile numbers (including the hosted and simulated million-row window tests, idle control and selection probe) are non-evidence. The earlier single release runs also lacked controls. Supersede them only with the following measurements. Do not infer a pass from a missing sample.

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

The benchmark copy of [File Pilot](https://filepilot.tech/download) was downloaded to target/FPilot-latest.exe and verified as version 0.8.5.0 with a valid Authenticode signature. The existing installation was left intact. Local Hyper-V access was denied, Defender exclusions were unreadable and PresentMon was absent from PATH. The native null window compiled, but the local probe lost foreground focus. No latency samples from it qualify. See [live and throughput tests](WINDOWS-TESTS.md).

## Windows release measurements, 20 December 2026

The [scratch run at bf2be53](https://github.com/bremsstrahlung-57/bob/actions/runs/50639205588/job/156255337944) used Windows Server 2025, AMD EPYC 7763, four logical processors and Rust 1.100.1. Both backends ran on the same dedicated 8 GiB NTFS VHDX. The job verified the temporary Defender exclusion for S:\bob-bench-fixtures and removed it in cleanup. The run alternated order over 30 blocks per cache state and size. All 840 samples were present. No other test ran concurrently on this VM. Physical host load was outside our control. Treat these as hosted measurements.

Cells show median (IQR width) in milliseconds except byte counts. The first table times enumeration including entry creation. The second shows the remaining costs separately. Total is the median of per-run sums. The filter column measures collecting matches, excluding a subsequent sort and UI work. Byte figures round up reserved capacity per entry. The legacy column measures the input vector before packing. Both representations can coexist during the benchmark, so this is not a peak memory figure.

| Entries | Cache | std (ms) | Win32 (ms) |
|---:|---|---:|---:|
| 1 | cold | 0.44655 (0.05982) | 0.44700 (0.03735) |
| 1 | warm | 0.08570 (0.00640) | 0.08455 (0.00830) |
| 10 | cold | 0.93050 (0.09502) | 0.92975 (0.12777) |
| 10 | warm | 0.11780 (0.01710) | 0.11825 (0.00915) |
| 100 | cold | 1.86160 (0.19855) | 1.84560 (0.21320) |
| 100 | warm | 0.21755 (0.01298) | 0.19780 (0.00998) |
| 1,000 | cold | 14.54 (1.94) | 10.04 (0.84) |
| 1,000 | warm | 1.12 (0.05) | 0.97 (0.06) |
| 10,000 | cold | 144.48 (7.99) | 28.49 (2.05) |
| 10,000 | warm | 9.64 (0.23) | 7.14 (0.17) |
| 100,000 | cold | 1449.46 (46.61) | 209.56 (14.94) |
| 100,000 | warm | 99.23 (6.66) | 74.67 (5.02) |
| 1,000,000 | cold | 13988.61 (319.14) | 2020.38 (53.62) |
| 1,000,000 | warm | 980.96 (12.50) | 728.90 (7.79) |

| Entries | Cache | Backend | Enumerate | Allocate | Sort | Total | Filter | Legacy B | Pages B | With indexes B |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 100,000 | cold | std | 1449.46 (46.61) | 24.70 (0.75) | 2.27 (0.11) | 1476.55 (46.88) | 0.18 (0.03) | 244 | 63 | 81 |
| 100,000 | cold | win32 | 209.56 (14.94) | 26.07 (1.43) | 2.37 (0.13) | 238.94 (15.58) | 0.19 (0.03) | 244 | 63 | 81 |
| 100,000 | warm | std | 99.23 (6.66) | 25.00 (1.71) | 2.30 (0.17) | 127.12 (8.95) | 0.20 (0.04) | 244 | 63 | 81 |
| 100,000 | warm | win32 | 74.67 (5.02) | 25.46 (1.80) | 2.32 (0.08) | 102.19 (7.80) | 0.20 (0.01) | 244 | 63 | 81 |
| 1,000,000 | cold | std | 13988.61 (319.14) | 239.86 (8.57) | 20.91 (0.39) | 14249.10 (319.47) | 1.76 (0.10) | 216 | 64 | 80 |
| 1,000,000 | cold | win32 | 2020.38 (53.62) | 239.77 (7.16) | 21.06 (0.49) | 2281.94 (59.31) | 1.75 (0.12) | 216 | 64 | 80 |
| 1,000,000 | warm | std | 980.96 (12.50) | 241.17 (6.30) | 21.08 (0.35) | 1247.16 (15.29) | 1.77 (0.04) | 216 | 64 | 80 |
| 1,000,000 | warm | win32 | 728.90 (7.79) | 242.31 (4.95) | 20.89 (0.17) | 993.98 (6.66) | 1.73 (0.04) | 216 | 64 | 80 |

At 1M the model used 64 bytes per entry plus 16 bytes for the two indexes, down from 216 bytes for the input rows. At 100k the combined figure exceeded 80 bytes by one byte. The 1M search found all 10,000 matches. The strict small-folder comparison missed at one cold entry and ten warm entries, each by 0.00045 ms.

## Small-directory rerun, 21 December 2026

After moving the short search pattern to the stack, the [small-folder workflow at fc465f9](https://github.com/bremsstrahlung-57/bob/actions/runs/50752464113/job/156612293733) collected 360 valid release samples on an Intel Xeon 6973P-C runner with four logical processors. It verified the same fixture exclusion and used the same alternating order and cold-remount protocol. Compare columns within each row. The previous runner used another CPU.

| Entries | Cache | std (ms) | Win32 (ms) |
|---:|---|---:|---:|
| 1 | cold | 0.09410 (0.01377) | 0.09285 (0.01185) |
| 1 | warm | 0.06320 (0.00385) | 0.06425 (0.00325) |
| 10 | cold | 0.52180 (0.14750) | 0.56035 (0.14983) |
| 10 | warm | 0.08585 (0.00912) | 0.08560 (0.00978) |
| 100 | cold | 1.10950 (0.10918) | 1.09500 (0.08163) |
| 100 | warm | 0.15550 (0.02700) | 0.14590 (0.00557) |

The no-slower gate failed at one warm entry by 1.05 microseconds and ten cold entries by 38.55 microseconds. The comparison uses medians with no tolerance. The IQR widths describe variability and do not change the acceptance rule.

## Display measurement limitations

The [hosted display check](https://github.com/bremsstrahlung-57/bob/actions/runs/50752469979/job/156612309907) reported no measurable refresh rate. The local calibration lost focus. Neither provides a valid floor. There is no passing latency or scroll result.

Use tools/scroll.ps1 -PresentMon PATH -ProcessId PID -Csv OUTPUT -Hz HZ on an interactive desktop with the [PresentMon console application](https://github.com/GameTechDev/PresentMon/blob/main/README-ConsoleApplication.md). Start at the first row of the 10k fixture. Focus the list and leave the pointer over it. The probe sends wheel input throughout the timed capture. Use -ReadOnly instead of -PresentMon to analyze an existing trace, with -SwapChain ADDRESS if needed. Check that scrolling continued throughout and reject stationary captures. The script reports displayed frame durations, dropped frames and over-budget counts. Its aggregation was checked with synthetic CSV data only.

## Local Windows interaction

On 20 December 2026, a Windows 11 machine with an Intel Core i5-8265U ran the optimized release build of million_in_window. In one run with one million generated names, 512 rows appeared at 29.2762 ms, Down selected a row at 29.3065 ms and all rows appeared at 1.655424 s. This is a single application-state observation. It excludes physical directory enumeration and display latency. The hosted disk measurements above were made on different machines.

## Window interaction and idle

The [release window test at f485275](https://github.com/bremsstrahlung-57/bob/actions/runs/50635760866/job/156244520667) verified that pressing Down during loading kept the same selection when sorting completed. These are individual functional diagnostics, excluded from selection latency comparisons.

| Source | First visible rows | First update | Down selected | All rows visible |
|---|---:|---:|---:|---:|
| Generated 1M | 512 | 80.734 ms | 80.761 ms | 1.149 s |
| Physical 1M | 1,024 | 285.077 ms | 285.106 ms | 1.694 s |

The physical window reopened a previously scanned directory. The times end at application state, before screen presentation. The [idle traces](adr/0002-windows-idle.md) showed zero render spans but measurable CPU in every state. The [UI Automation check](adr/0007-windows-accessibility.md) found no list items.
