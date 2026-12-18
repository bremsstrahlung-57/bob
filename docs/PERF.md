# Performance baseline

## Protocol

Measure on the same desktop and temporary directory for each app. Separate enumeration plus metadata and sorting from filtering and visible response. Exclude fixture creation and cleanup. Record build profile and cache conditions. Compare like endpoints only. Never treat process creation, a render callback or a completed scan as a displayed frame.

Use generated folders of 10,000, 100,000 and 1,000,000 entries, Unicode names and a deep path beyond the legacy Windows limit. Check counts and names before accepting samples. Report errors and missing samples.

For input measure the delay from dispatch to a changed selection on screen. Report the nearest-rank p99 and the sample count. Require Bob to be strictly faster than File Pilot and below a display interval. Measure scrolling separately. Idle acceptance requires both zero CPU and no timer wakeups. CI memory and performance limits need repeatable measurements on a stable runner.

## Windows machine

Windows 11 Pro build 26300, Intel Core i5-8265U, 8,459,948,032 bytes physical memory, 1366 × 768 at 60 Hz. Temporary files were on C: NTFS. Rust 1.100.1, MSVC. Explorer 10.0.26100.10248 and File Pilot 0.7.0.0. Measurements below are local observations, not release guarantees.

## Selection response

Run in PowerShell with the File Pilot executable path adjusted for the machine.

```powershell
cargo build --locked -p bob
cargo run --locked --release -p bob-bench -- 10k pwsh -NoProfile -File tools/desktop.ps1 -FilePilot D:\FPilot.exe -Bob (Resolve-Path target/debug/bob.exe).Path -Folder
```

The probe needs an unobscured interactive desktop. It opens the same 10,000-file folder in each app, waits for loading, then alternates Up and Down between adjacent rows. It measures from a foreground check and key message dispatch to matching at least 90% of the changed pixels in a narrow vertical strip of the desktop. Each sample includes GDI capture time. This is software input to desktop readback. It excludes physical keyboard and display scanout. It does not measure scrolling or folder startup.

| App | Valid samples | Lower median (ms) | p99 (ms) | Maximum (ms) |
| --- | ---: | ---: | ---: | ---: |
| Explorer | 100 | 20.056 | 36.1009 | 36.1577 |
| File Pilot | 100 | 27.7438 | 38.0826 | 38.643 |
| Bob dev, 9bc56dd UI | 100 | 53.1842 | 67.2218 | 70.0221 |

File Pilot and Bob ran consecutively. Explorer needed a separate run after adding UI Automation focus on its file list. Runs that lost focus or failed to match pixels were rejected. The larger fixture was being generated in the background. Cache state was uncontrolled. Repeat with release Bob and an otherwise idle machine before attributing costs to GPUI. The dev executable measured 42,058,752 bytes using Get-Item. That includes Bob and all linked dependencies.

**Budget.** Require selection p99 below both the measured File Pilot p99 and one refresh interval (1000 ms divided by measured Hz). No scrolling frame may exceed the same interval. Bob missed the selection target. This sample cannot establish a toolkit blocker. No comparative data yet for startup, dragging or accessibility.

## Engine baseline

`cargo run --locked --release -p bob-bench -- all` creates new temporary folders, then times one std::fs::read_dir scan including metadata, lowercase keys and sort, followed by collecting matches for 東京. Every hundredth flat filename has a Unicode prefix. The deep tree ends in a Unicode filename. The cache was not flushed. Times include any background load. This run used the original scan implementation before trace instrumentation.

| Fixture | Scan and sort | Filter | Matches |
| --- | ---: | ---: | ---: |
| Deep leaf, parent path of 454 UTF-16 units | 457.9 µs | 600 ns | 0 |
| 10,000 | 28.565 ms | 596.2 µs | 100 |
| 100,000 | 1.1599568 s | 14.5658 ms | 1,000 |
| 1,000,000 | 16.8076927 s | 57.3991 ms | 10,000 |

The separate release run of `bob-bench 10k` with capacity reporting measured 330 bytes per entry rounded up. It includes reserved row slots and path, display name and lowercase key capacities. It excludes allocator overhead, Git, selection and rendering. Temporary directory length affects this value. Desktop CI prints it on each OS. A timing regression threshold on shared runners remains uncalibrated.

## M1 enumeration comparison

### Simulated interaction on Windows

On 2026-12-18 the Windows machine above ran `cargo test --locked -p bob million_in_window -- --ignored --nocapture` in the unoptimized test profile. A generated backend emitted one million sequential names into a real GPUI window. With cached natural keys the first observed update showed 512 rows at 87.8887 ms. The Down command selected a row at 88.022 ms and the same path remained selected when all rows were available at 1.9428292 s. This single sample measures model state from window setup, excluding physical enumeration and pixel presentation.

### Physical million-entry window test

[GitHub Actions run 50277992796](https://github.com/bremsstrahlung-57/bob/actions/runs/50277992796) ran commit `813658a` on 2026-12-18. The Windows hosted runner reported an AMD EPYC 9V45 with four logical processors and Rust 1.100.1. Both tests used the unoptimized test profile. Run the manual **Million-entry Windows test** workflow to reproduce. Ordinary desktop checks skip this fixture.

The physical test created 1,000,000 empty files in a new temporary directory. Every hundredth name had a Unicode prefix. Creation took 1,101.7419649 s. A first pass through the Windows backend and streaming model published 256 entries after 223.714 ms and finished enumeration at 1.3011787 s. The GPUI test then reopened that directory with a warm filesystem cache.

| Window test | First observed rows | First update | Down command selected a file | All rows available |
| --- | ---: | ---: | ---: | ---: |
| Generated names | 512 | 85.8923 ms | 85.9254 ms | 1.3828334 s |
| Physical files | 1,024 | 375.8145 ms | 375.837 ms | 1.944414 s |

Each row is one run measured from window setup. Both tests confirmed that the selected path survived the final update. The command ran inside the application. The times exclude keyboard dispatch and pixel presentation and cannot establish p99 latency. The physical test took 1,765.32 s including creation and cleanup. Do not compare these times directly with the release scan on the local Windows machine.

### Physical enumeration on the local Windows machine

On the same machine, a separate release `bob-bench 10k` run warmed the folder with std and checked each sorted result against it, including metadata. The million-file benchmark was cleaning up in the background. Times below follow execution order.

| Fixture | Win32 | std | std | Win32 |
| --- | ---: | ---: | ---: | ---: |
| Deep Unicode leaf | 2.0821 ms | 428.3 µs | 435.2 µs | 1.1848 ms |
| 10,000 files | 74.6232 ms | 105.687 ms | 51.1544 ms | 45.8336 ms |

Win32 was faster in each adjacent comparison on the flat folder. The single-entry result favors std. Retest on network shares and with background work stopped. The intervals overlap across runs.

## Traces

Set `BOB_TRACE=1` in the process environment and redirect standard error. The benchmark writes CSV after measurement. Bob writes after the event loop returns. The bounded buffer discards excess events. Times are process-relative nanoseconds. A render span ends at element construction, before display. No filenames or key values are logged.

## Windows idle and accessibility

`tools/idle.ps1` queries UI Automation descendants after startup and samples process CPU time without input. Use the same command as the desktop test with `tools/idle.ps1 -Bob (Resolve-Path target/debug/bob.exe).Path -Folder` after `-File`. Build the control using `cargo build --locked --example idle_control` and repeat with the executable in target/debug/examples. The control ignores the folder argument.

| Dev executable | Fixture | Elapsed ms | Process CPU ms | UIA descendants | List or data items |
| --- | --- | ---: | ---: | ---: | ---: |
| Bob, same binary as selection test | 10,000 files | 30031.6852 | 453.125 | 0 | 0 |
| GPUI 0.2.2 control | Empty div | 30020.5828 | 968.75 | 0 | 0 |

Neither process met zero CPU. The background fixture generator was active and the windows were sampled separately. These are process totals, not per-thread attribution or timer wakeup counts. The control demonstrates activity without Bob code. GPUI's Windows redraw loop is a candidate for a [focused change](adr/0002-windows-idle.md). The file list was invisible to this UI Automation query. That establishes an accessibility gap in Bob, not the impossibility of adding a provider.
