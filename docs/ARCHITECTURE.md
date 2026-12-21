# Bob

## Beta architecture

The Bob executable owns the GPUI window. The file list receives immutable pages while the folder is being scanned. Filtering and sorting run in the background. Selection follows stable row indexes within each scan. See [the release measurements](PERF.md) for observed performance and idle CPU use.

## Boundaries

Keep the bob executable as the UI package. Extract existing code into workspace libraries where it can be tested without a window. See [the decision](adr/0001-engine.md).

| Owner | Responsibility |
| --- | --- |
| core | Plain entry and repository data, paths and shared contracts |
| fs-backend | Enumeration, metadata, platform adapters and test doubles |
| model | Compact pages, cached natural keys, filtering and index sorting |
| watch | Native events, rename pairing, coalescing and recovery on overflow |
| jobs | Transfer, conflicts, progress, recovery, undo and redo |
| shell-integration | Native menus, icons, and clipboard |
| ui | Input, layout, selection, immutable view data and presentation |
| index, vfs, preview, commands, session | Unscheduled design ideas only |

## Engine and jobs

Bob subscribes to folder changes before scanning. It discards stale results after navigation and requests a rescan after a watcher overflow. The Windows event loop still wakes while idle.

Each browser window owns a queue and session history. A worker runs a batch and sends progress, conflicts, history entries and completion through a bounded channel. The worker sleeps while paused or waiting for a conflict decision. The jobs crate owns filesystem changes and recycling without GPUI types. Windows shell integration exchanges CF_HDROP paths and Preferred DropEffect. See [transfer decisions and recovery](adr/0006-jobs.md).

## Toolkit review

Keep GPUI provisionally. Test the exposed accessibility tree, native drag to Explorer, launch to visible content and release size separately. A missing provider in Bob alone does not prove a toolkit limitation. Try a native window adapter before considering a replacement. Keep platform handles and GPUI types outside the engine.
