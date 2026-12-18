# Bob

## Baseline at cb47050

The executable owns the GPUI window. Browser::visit resets the query, then reload starts independent directory and Git tasks. Each completion checks the navigation generation. The scan gathers metadata, builds lowercase keys and sorts the entire folder before publishing. Browser::filter builds visible indices and sorts on the window thread. The virtual list builds only visible rows. Selection refers to visible positions, so reorder translates positions back to row indices first.

The current model cannot show the first row before a scan finishes. Filtering, select-all, properties and some process launches can stall the UI. Startup reads the working directory. A one-shot timer hides the zoom picker. No watcher exists. Copy writes directly to the destination and can leave partial output. A busy flag serializes operations. Clipboard paths for paste live in Browser.

## Boundaries

Keep the bob executable as the UI package. Extract existing code into workspace libraries where it can be tested without a window. See [the decision](adr/0001-engine.md).

| Owner | Responsibility |
| --- | --- |
| core | Plain entry and repository data, paths and shared contracts |
| fs-backend | Enumeration, metadata, platform adapters and test doubles |
| model | Ordering and filtering, later column storage, interned names, natural keys and incremental grouping |
| watch | Native events, rename pairing, coalescing and recovery on overflow |
| jobs | Transfer, conflicts, progress, recovery, undo and redo |
| shell-integration | Native menus, icons, and clipboard |
| ui | Input, layout, selection, immutable view data and presentation |
| index, vfs, preview, commands, session | Future search, virtual namespaces, inspection, actions and persistent state |

## Engine and jobs

M1 moves ownership to engine threads. Subscribe before scanning. Send bounded batches tagged with folder generation, reconcile changes during enumeration and rescan on loss. Publish immutable snapshots with stable identifiers. Discard stale results and retire large buffers off the window thread. Wake on messages or OS events only. Compare equivalent metadata work before choosing platform APIs. Linux getdents/statx cannot serve as a macOS implementation.

Each browser window owns a queue and session history. A worker runs a batch and sends progress, conflicts, history entries and completion through a bounded channel. The worker sleeps while paused or waiting for a conflict decision. The jobs crate owns filesystem changes and recycling without GPUI types. Windows shell integration exchanges CF_HDROP paths and Preferred DropEffect. See [transfer decisions and recovery](adr/0006-jobs.md).

## Proposed M3 after M2 verification

Start with tabs and reopen closed tab. Give each tab independent navigation, selection and watch state. Keep jobs alive when a tab closes. Test closing a tab during a scan, a conflict and a paused copy. Next add cancellable recursive search with flattened results and a spacebar inspector that reads only the selected file on a worker. Measure input latency during search on the existing fixtures before adding a global index.

## Toolkit review

Keep GPUI provisionally. Test the exposed accessibility tree, native drag to Explorer, launch to visible content and release size separately. A missing provider in Bob alone does not prove a toolkit limitation. Try a native window adapter before considering a replacement. Keep platform handles and GPUI types outside the engine.
