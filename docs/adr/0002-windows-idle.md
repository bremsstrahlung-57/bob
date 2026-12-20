# Prototype demand-driven redraw before replacing GPUI

Source finding, awaiting attribution. GPUI 0.2.2 on Windows starts a VSyncProvider thread in WindowsPlatform::begin_vsync_thread. In gpui/src/platform/windows/platform.rs lines 240–269 the thread waits for vertical sync, checks for device loss and calls RedrawWindow with RDW_INVALIDATE for every registered window. There is no dirty or visibility check. This explains periodic invalidations even without input. It does not establish how many reach Bob render or which thread consumes the measured CPU. Until focused, covered and minimized ETW traces confirm the cause, the idle gate remains open. See the [protocol](../PERF.md).

Test a small upstream change that parks the thread until a frame is requested. Preserve device-loss recovery, resize, animation, cursor blinking and input wakeups. Compare the empty window and Bob again, including the latency of the first key after idle. Do not replace the toolkit or maintain a fork until this is tested.

Separately, expose the visible items and selection through a native UI Automation provider attached to the window. Verify navigation using a screen reader. For outgoing drag try the Windows OLE drag source API on a shell thread and measure a real drop before declaring a blocker.
