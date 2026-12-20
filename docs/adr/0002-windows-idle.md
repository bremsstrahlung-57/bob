# Prototype demand-driven redraw before replacing GPUI

Measured on the Windows hosted runner. GPUI 0.2.2 on Windows starts a VSyncProvider thread in WindowsPlatform::begin_vsync_thread. In gpui/src/platform/windows/platform.rs lines 240–269 the thread waits for vertical sync, checks for device loss and calls RedrawWindow with RDW_INVALIDATE for every registered window. There is no dirty or visibility check. This explains periodic invalidations even without input. This loop continues while minimized. The idle gate fails. See the [protocol](../PERF.md).

## Release trace, 2026-12-20

[Actions job 156249522963](https://github.com/bremsstrahlung-57/bob/actions/runs/50637356838/job/156249522963) ran commit 5ff206d. Bob opened 10,000 files on Windows Server. These are single diagnostic captures, not comparative timing estimates. Each interval had no intentional input. The WPR GeneralProfile and Power profiles captured context switches, timers and periodic and one-shot timer stacks. The [trace archive](https://github.com/bremsstrahlung-57/bob/actions/runs/50637356838/artifacts/17371376502) expires after two days.

| State | Seconds | Bob render spans | Process CPU ms | Main thread ID / CPU ms | VSyncProvider ID / CPU ms | notify ID / CPU ms |
|---|---:|---:|---:|---|---|---|
| Focused | 30.084 | 0 | 218.750 | 5512 / 109.375 | 4940 / 93.750 | 3524 / 15.625 |
| Minimized | 30.087 | 0 | 375.000 | 6784 / 218.750 | 5240 / 156.250 | No measurable CPU |
| Covered | 30.024 | 0 | 171.875 | 5200 / 93.750 | 3160 / 62.500 | 8316 / 15.625 |

The CSV contained startup renders in all three states. None started in the idle interval. The process CPU totals are accounted for by the listed threads. The timestamp offsets use process creation as an approximation for trace initialization.

The ETW thread names and context switches explain the CPU use. In the full traces, including roughly three seconds of settling, VSyncProvider resumed 2,075, 2,067 and 2,091 times respectively. Its median intervals were 15.836, 15.834 and 15.829 ms. The main thread resumed 2,142, 2,190 and 2,086 times at nearly the same cadence. GPUI calls DwmFlush in platform/windows/vsync.rs and invalidates windows even when Bob constructs no new elements. This is a compositor wait, not evidence of a Bob render timer.

A second source is notify 7. Its Windows loop waits with a 100 ms timeout in src/windows.rs at line 141. The focused and covered traces show median intervals of 104.626 and 104.572 ms. A watcher change alone would leave the main and VSyncProvider wakeups. Timer stacks have not been attributed individually, so no zero-timer claim is warranted.

Test a small upstream change that parks the thread until a frame is requested. Preserve device-loss recovery, resize, animation, cursor blinking and input wakeups. Compare the empty window and Bob again, including the latency of the first key after idle. Do not replace the toolkit or maintain a fork until this is tested.

Separately, expose the visible items and selection through a native UI Automation provider attached to the window. Verify navigation using a screen reader. For outgoing drag try the Windows OLE drag source API on a shell thread and measure a real drop before declaring a blocker.
