<p align="center"><img src="docs/bob.png" width="128" alt="Bob folder logo"></p>
<h1 align="center">Bob</h1>
<p align="center">A desktop file manager for Windows, Linux and macOS · <strong>v0.4.3 Beta</strong></p>
<p align="center"><a href="https://github.com/bremsstrahlung-57/bob/releases/download/v0.4.3/bob-v0.4.3-windows-x86_64-setup.exe">Install for Windows x64</a> · <a href="https://github.com/bremsstrahlung-57/bob/releases/tag/v0.4.3">All downloads and checksums</a> · <a href="CHANGELOG.md">Changelog</a></p>

> **Beta software.** Expect bugs. Back up important files before using Bob to move, replace or delete them.

![Bob on Windows showing recent folders, drive usage and Git status in Details view](assets/screenshots/bob-windows.png)

## Features

- Browse in tabs, star folders and see Windows drive usage in the sidebar. Large folders appear in batches so you can select files while the rest load.
- Sort names naturally (`file2` before `file10`), filter the current folder by name and manage local Git branches.
- Copy, move and delete in the background. Track transfer progress, pause a copy or resolve conflicts with Skip, Keep Both or Replace.
- Undo and redo transfers during the current session. On Windows, use the Recycle Bin, exchange copied or cut files with Explorer and work with long paths.

## Get started

**Windows x64** — Run the [installer](https://github.com/bremsstrahlung-57/bob/releases/download/v0.4.3/bob-v0.4.3-windows-x86_64-setup.exe) for your account. Press the Windows key and type **Bob** to open your home folder. You can also choose a desktop shortcut during setup. To uninstall, open **Settings → Apps → Installed apps**.

The [portable EXE](https://github.com/bremsstrahlung-57/bob/releases/download/v0.4.3/bob-v0.4.3-windows-x86_64.exe) runs without installation. Both Windows downloads are unsigned.

**Linux and macOS** — Extract the Linux archive and run `./bob`, or open the macOS app for your processor. The macOS builds are ad hoc signed and not notarized.

Bob opens the current folder by default. Pass a path to open another folder, for example `bob.exe "D:\Projects"`. Install Git on your PATH to see repository status and manage local branches.

### Package managers

**macOS · Homebrew** — Install Bob from the project's own tap. macOS may block the app because it has not been notarized. Check for an existing `Bob.app` in Applications first.

```sh
brew install --cask bremsstrahlung-57/tap/bob-fm
```

**Windows · Scoop** — Add the project's bucket once, then install the portable build.

```powershell
scoop bucket add bob https://github.com/bremsstrahlung-57/homebrew-tap
scoop install bob/bob-fm
```

Open **Bob** from **Scoop Apps** in Start or run `bob-fm` in a terminal.

**Windows · WinGet** — [Track the WinGet submissions](https://github.com/microsoft/winget-pkgs/pulls?q=is%3Apr+Bremsstrahlung57.Bob). Use the installer or Scoop while review is pending.

The [package workflow](https://github.com/bremsstrahlung-57/homebrew-tap/actions/workflows/packages.yml) checks for new public releases every six hours.

## Performance

On an **Intel Core i5-8265U** running Windows 11, a single release run with one million generated entries showed 512 rows after **29.28 ms** and all rows after **1.66 s**. This measured application state with generated names. It excluded disk enumeration and screen presentation.

With **one million real files** on an AMD EPYC 7763 Windows runner, the Win32 backend produced these medians across 30 runs per cache state.

| Operation | Cold | Warm |
| --- | ---: | ---: |
| Scan, allocate and sort | 2.28 s | 994 ms |
| Filter by name | 1.75 ms | 1.73 ms |

The model used **80 bytes per entry** including both indexes on this fixture. See [measurements and methodology](docs/PERF.md) for the sizes, timing ranges and limitations.

## Known Issues

- Idle CPU use is above zero, including when minimized. Windows UI Automation cannot access the file list.
- Release input latency relative to Explorer and File Pilot has not been measured. Scroll timing is also unverified.
- Cold runs dismounted and remounted a dedicated NTFS VHDX before each sample. The host disk cache may still have held data.
- Replacing a file takes two renames. After an interruption, check both the destination and [recovery history](docs/adr/0006-jobs.md). Undo history ends when Bob exits.

## Not Planned Yet

Split panes, a dedicated preview pane, global indexed search, archive browsing, network and cloud integration, and plugins.

<details>
<summary>Browsing and keyboard shortcuts</summary>

Ctrl+T opens a tab in the current folder. Right-click a folder to open it in a new tab. Ctrl+Tab and Ctrl+Shift+Tab cycle through tabs. Ctrl+W closes a tab when more than one is open.

Use the star in the address bar or Ctrl+D to add or remove the current folder from **Starred**. Click the current folder name or press Ctrl+L to edit its full path inline. Type part of a file or folder name to see matches. Use ↑ and ↓ to select, Tab to complete, Enter to open, or Esc to cancel.

On Windows, right-click an item and choose **Properties** to open the native Windows property sheet.

Choose **Places → Recycle Bin** to manage deleted files and folders inside Bob. Click a column heading to sort, press Ctrl+F to filter names and original locations, or press F5 to refresh. Use Ctrl-click or Shift-click to select multiple entries. **Restore** returns selected items to their original locations and stops if a name is already in use.

**Delete permanently** affects the selection. **Empty Recycle Bin** includes items hidden by the filter. Both require confirmation and cannot be undone. Press Esc to cancel or use Back to return to the folder.

Open **Settings** with Ctrl+, to choose a theme, installed font, font size, row spacing, alternating colors and image previews. Theme, font, date and startup view choices open in separate pop-ups. Press Esc to dismiss a pop-up without leaving Settings.

Bob includes IBM Plex Mono Regular under the [SIL Open Font License](assets/ibm-plex-mono/OFL.txt). Choose **IBM Plex Mono** to restore Bob’s default or **System default** to use the operating system font. **Add font** loads a local TTF or OTF file just for Bob. Keep that file in place so Bob can reload it next time.

Click **Starred**, **Storage** or **Places** to collapse or expand that section. Bob remembers each choice. On Windows, local drive bars show used space and turn red at 90% usage. Hover to see free and total capacity. F5 or reopening Storage refreshes the readings.

**Modified date** switches between relative time and local calendar dates. File sizes can use decimal KB or binary KiB. Startup options control the initial view, sidebar and hidden files. Bob saves preferences and starred folders locally. Tabs last for the current session.

Click the branch name in the footer to switch local branches or create one from the current commit. To delete a local branch, click its trash icon and confirm. Bob uses Git’s normal deletion checks and leaves remote branches alone.

Double-click a folder to enter it or a file to open it with the system default app. Click a parent folder in the path bar to jump there. Click the current folder name to type a path. The copy icon copies the selected paths, or the current folder path when nothing is selected.

Right-click a file, folder or selection for actions and properties. Right-click empty space to create items, paste or change the view. Use **Sort by** or click a column heading to sort by name, Git status, type, modification time or size. Click again to reverse the order. Folders stay first. Narrow windows keep Modified in the menu.

**Open with** lists detected applications for the selected file or folder. On Windows, **Windows menu…** opens the Explorer menu, including available shell extensions. Bob shares file lists and cut or copy intent with Explorer through the Windows clipboard. Other platforms use a selection inside Bob.

Hold Ctrl and scroll up for larger icons or down for more detail. The bottom-right view button and **View** menu offer Details, List, Columns, and medium, large or extra-large icons. The icon views show previews for common image files.

Recents keeps the last ten files and folders opened in Bob on this device. Use the × beside Recents to clear the list. The sidebar filter searches across sections, including collapsed ones.

Click the bottom filter or press Ctrl+F to match part of a name in the current directory, ignoring case. Press Esc to clear the filter. Hidden shows dotfiles and files with the Windows hidden attribute in gray.

New files and folders appear inline with `NewFile` or `NewFolder` selected. Type a name and press Enter to create the item, or Esc to cancel.

Large folders appear in batches. You can select entries before the scan finishes. Bob watches the open folder for changes and scans it again after a short burst of events. If watching is unavailable, use F5.

| Action | Keys |
| --- | --- |
| Select and open | Up, Down, Enter |
| Parent folder | Backspace or Alt+Up |
| Back or forward | Alt+Left or Alt+Right |
| Go to a path | Ctrl+L |
| Show or hide the sidebar | Ctrl+B |
| Copy paths as text | Ctrl+Shift+C |
| Filter names or clear filters | Ctrl+F or Esc |
| Show hidden items | Ctrl+H |
| Refresh files and Git | F5 or Ctrl+R |
| Select several items | Shift+click for a range, Ctrl+click to toggle, Ctrl+A for all visible items |
| New file or folder | Ctrl+N or Ctrl+Shift+N |
| Rename in place | F2, then Enter to save or Esc to cancel |
| Copy, cut or paste | Ctrl+C, Ctrl+X, Ctrl+V |
| Undo or redo a completed transfer item | Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z |
| Move to Trash after confirmation | Delete |

On macOS you can also use Command in place of Ctrl.

</details>

## Build from source

Use stable Rust with Cargo. Install Git on your PATH for repository status. Windows builds use the MSVC toolchain and Windows SDK. On macOS use Xcode with the Metal compiler. For Ubuntu see the desktop libraries in [.github/workflows/desktop.yml](.github/workflows/desktop.yml).

```sh
cargo run --locked --release -- .
```

### Build the Windows installer

Install Inno Setup 6 for your account, then run these commands from the project folder in PowerShell.

```powershell
cargo build --locked --release
./tools/windows-manifest.ps1 -Executable target/release/bob.exe
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" /DBobVersion=0.4.3 tools/bob.iss
```

The installer appears in `target/release` with a filename ending in `-setup.exe`.

## License

Bob is licensed under the [Apache License 2.0](LICENSE).
