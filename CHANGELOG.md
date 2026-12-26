# Bob changelog

## Unreleased

## [0.4.3] — 2026-12-26

Bob 0.4.3 is a beta. Back up important files before moving, replacing or deleting them.

### Windows Recycle Bin

- Rows now span the full width of the list and stay aligned with the Name, Original location, Date deleted and Size column headers, including with long filenames and narrow windows.

## [0.4.2] — 2026-12-26

Bob 0.4.2 is a beta. Back up important files before moving, replacing or deleting them.

### Windows Recycle Bin

- Open Places → Recycle Bin to manage deleted files and folders inside Bob. Use Back to return to your folder.
- Filter by name or original location and sort by name, location, deletion date or size. Hover over an item for the exact deletion time.
- Restore selected items to their original locations. Bob stops if a name is already in use.
- Delete selected items permanently or empty the entire bin. Both actions require confirmation. Empty Recycle Bin includes items hidden by the filter.

## [0.4.1] — 2026-12-25

Bob 0.4.1 is a beta. Back up important files before moving, replacing or deleting them.

### Browsing

- Click the address bar or press Ctrl+L to edit the path in place. Type part of a name to see matching files and folders. Use the arrow keys to select, Tab to complete, Enter to open and Esc to cancel.
- Reopen the last ten files and folders from Recents. Bob saves this history locally. Click × beside Recents to clear it.
- Filter sidebar entries across collapsed sections. Use the bottom filter or Ctrl+F to narrow the current folder by name.
- Create files and folders inline with NewFile or NewFolder selected. Type a name and press Enter to create the item or Esc to cancel.
- The header takes up less space and uses icons for Settings, Filter and Refresh.

### Windows

- Properties now opens the native Windows property sheet for files and folders.
- Open the Recycle Bin in Explorer from Places in the sidebar.

## [0.3.1] — 2026-12-25

Bob 0.3.1 is a beta. Back up important files before moving, replacing or deleting them.

### Browsing

- Open folders in tabs with independent history, filters, sorting and views. Use Ctrl+T to open a tab, Ctrl+Tab to switch and Ctrl+W to close.
- Star the current folder with Ctrl+D. Collapse Starred, Storage and Places independently. Bob remembers starred folders and collapsed sections between sessions.
- See used space on Windows drives and hover for free and total space. Bars turn red at 90% usage.
- Open Pictures, Videos and other Windows folders at their registered locations, including redirected folders. Press Ctrl+L to see the full path.

### Git

- Click the branch name in the footer to switch local branches, create a branch from the current commit or confirm a deletion. Bob uses Git’s normal safety checks.

### Settings

- Choose from ten color schemes, including light and high-contrast options. Bob now includes IBM Plex Mono Regular as its default font. Choose an installed font or load a local TTF or OTF file.
- Customize font size, row spacing, alternating colors, image previews, date formats and file size units. Choose the startup view and whether to show hidden files and the sidebar.

### Responsiveness

- Use a bounded cache of Windows thumbnails for icon views. Load previews outside the interface thread and discard requests for folders you have left.
- Allow sorting to finish before starting an automatic refresh. Skip Git status checks for folders you pass through quickly.

## [0.2.0-beta.1] — 2026-12-21

Bob is now in beta. Expect bugs and back up important files before working with them.

### Browsing

- Store directory entries in compact pages, build paths on demand and sort row indexes in parallel.
- Cancel outdated name filters in the background and reuse Windows directory buffers.

### File operations

- Recover interrupted replacements at startup, including replacements during undo and redo.
- Offer Retry and Skip for locked copies. Recognize Recycle Bin entries when Windows expands a short folder name.
- Schedule transfers by disk, copy batches of small files in parallel and request block cloning for eligible files on supported volumes.

### Documentation and limitations

- Add a Bob logo, release measurements and Windows recovery instructions.
- Idle CPU remains above zero. The file list lacks Windows UI Automation support. Release input latency and scroll timing remain unverified.

### Windows packaging update

- Install Bob for your account with a Start menu shortcut and an optional desktop shortcut. The installer and app use the Bob logo. Remove Bob from Installed apps in Settings.

## [0.2.0-alpha.2] — 2026-12-18

This preview adds a transfer queue and session undo. Try it with disposable files first. Keep backups of important data.

### File operations

- Exchange file selections and cut or copy intent with Explorer on Windows.
- Queue paste and recycle operations. Pause, resume or cancel copies, see transfer progress and resolve conflicts individually or for a batch.
- Stage copies before publishing and retain replaced items for session undo and redo. Verify ordinary file contents before recycling cross-volume sources.
- Preserve Windows access permissions and folder timestamps on copy. Include long-path support in Windows release packaging.

### Browsing and downloads

- Sort numbers in filenames by value, including across streamed batches. For equal values, shorter digit runs come first. Folders still appear first.

- Version tags now build and publish Windows and Linux x64 executables and macOS apps for Apple Silicon and Intel. Each GitHub Release includes SHA-256 checksums and notes from this changelog.

### Known limits

- Undo works one item at a time until Bob closes. Cross-volume moves have separate copy and recycle steps. On macOS, restore deleted items in Finder.
- Recovery folders can retain replaced files and undone copies. Bob does not replay the journal after a crash. Read the [recovery guide](docs/adr/0006-jobs.md) before removing recovery files.
- Copies stop at symbolic links and Windows junctions. Live Explorer clipboard exchanges, native trash restore and moves between physical volumes still need end-to-end testing.

## [0.2.0-alpha.1] — 2026-12-13

This preview covers the performance baseline and the first part of the browsing engine.

### Browsing

- Large folders start showing entries during enumeration. Later batches share the earlier pages. Selection follows the same row as sorting changes its position within a scan.
- Sorting and filtering run in the background. Bob discards results from older queries and folders.
- The open directory now refreshes automatically. Bob combines bursts of native file events, pairs rename notifications and requests a fresh scan when events are lost. Edits and confirmations defer refresh.
- Windows uses large-buffer Win32 enumeration and falls back to the standard reader when the initial search fails. Linux and macOS keep the standard reader.

### Development and measurement

- Split file data, enumeration, sorting, jobs, shell integration, watching and benchmarks into workspace packages. The Bob executable still owns the GPUI window.
- Added temporary fixtures for deep paths, Unicode names and directories with 10,000, 100,000 or 1,000,000 files. Added a separate simulated million-entry window test.
- Added optional timing traces, Windows selection and idle probes, and an empty GPUI window for comparison. See [performance results and methods](docs/PERF.md).
- Desktop CI now checks the entire workspace and reports entry storage for the 10,000-file benchmark on Windows, Linux and macOS.

### Fixes

- Updated GitHub Actions checkout to v7.0.1 for SHA-256 repositories. The workflow verifies the exact event commit and also runs on pushes to master.
- Restored Linux build compatibility for GPUI's archive dependency. The lockfile keeps libc at 0.2.189 while xattr 0.2.3 still uses the removed Linux ENOATTR alias.

### Known limits

- Interaction during a physical million-entry scan remains unverified. The baseline measurements predate streaming.
- A full refresh can clear selection. Name sorting is still lexical. The Windows accessibility and idle CPU issues remain open.
- File operations still use the original implementation. A failed copy can leave partial output. File clipboard operations remain local to Bob. Undo, redo and the job journal are pending.

## [0.1.0] — 2026-12-13

- Initial GPUI file browser with navigation, selection, view modes, name filtering, sorting and Git status.
- Added basic file operations, application discovery, properties and Windows shell menus.
