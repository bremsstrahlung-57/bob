# Scope

This is a historical design checklist. It mixes implemented features with unscheduled ideas. See the [beta feature list](../README.md#features) for current support and [measurements](PERF.md) for verified results.

## P0 · Daily use

- System clipboard with CF_HDROP and preferred drop effect. Automatic refresh. Tabs and reopen closed tab.
- Queue copy and move jobs. Replace, skip, keep both and apply to all. Show progress, speed and time remaining. Support cancel and resume.
- Preserve timestamps, attributes, ACLs and alternate data streams. Define link and junction behavior. Support extended Windows paths (\\?\) and a longPathAware manifest. Handle reserved names, trailing dots and case collisions.
- Move across volumes by copying before deletion. Use IFileOperation for restorable Recycle Bin entries. Undo and redo.
- Drag in and out. Search the current folder, then recursive flat results, then global results. Spacebar inspector.
- Optional default manager for Win+E and folder activation with uninstall restoring defaults. UNC and network paths, Unicode, IME and per-monitor DPI.
- Single instance with bob --new-tab <path>. Cache folder sizes calculated in the background.

## P1 · Unscheduled ideas

- Split panes by dragging, copy to opposite pane, tree, Miller columns, columns view, grouping and sibling menus in breadcrumbs.
- GoTo ranked by frequency and recency, bookmarks, history and session restore. Command palette, configurable keys and sequences. Typeahead, pattern and inverse selection.
- Undoable batch rename with live preview, regex, counters, EXIF dates and collision resolution before execution.
- Lazy, asynchronous cached context menus with merged commands. Themes, font, spacing, reduced motion and saved layouts.
- Columns for dimensions, duration, owner, permissions and attributes. Image, video, PDF and embedded RAW thumbnails.
- Archives as folders with safe extraction, browsing, preview and drag out. Reject paths escaping the extraction root.
- In-process Git via gix, branch, ahead/behind and diff inspector. Cloud sync overlays.

## P2 · Additional tools

MFT disk treemap, duplicate detection by size then partial hash then BLAKE3, compare and sync, checksums, content search, extensions and scripts, tags, MTP, SFTP, optional modal keys, UIA or AccessKit, localization and optional Everything IPC.

## Acceptance criteria

Measure input-to-pixel p99 below one frame and keep every scrolling frame within budget. Allow interaction during streaming in a million-entry folder. Require idle CPU of 0% and no timer wakeups. Track bounded memory per entry and performance regressions in CI. Use atomic rename for crash-safe config writes. Journal operations. Fuzz and property-test paths and copying. Inject disk full, lock, permission and cancellation failures. Use temporary directories for tests.
