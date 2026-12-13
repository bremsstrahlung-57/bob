# Prototype demand-driven redraw before replacing GPUI

Proposed. The empty GPUI window consumed CPU with no Bob model or worker active. See [the controlled comparison](../PERF.md). GPUI 0.2.2 on Windows starts a VSyncProvider thread in WindowsPlatform::begin_vsync_thread. Each pass waits for the compositor and invalidates every window. Removing application timers alone cannot stop this loop.

Test a small upstream change that parks the thread until a frame is requested. Preserve device-loss recovery, resize, animation, cursor blinking and input wakeups. Compare the empty window and Bob again, including the latency of the first key after idle. Do not replace the toolkit or maintain a fork until this is tested.

Separately, expose the visible items and selection through a native UI Automation provider attached to the window. Verify navigation using a screen reader. For outgoing drag try the Windows OLE drag source API on a shell thread and measure a real drop before declaring a blocker.
