# Bob

See the [changelog](CHANGELOG.md) for version history and known limitations.

## Downloads

Download [Bob v0.2.0-alpha.2](https://github.com/bremsstrahlung-57/bob/releases/tag/v0.2.0-alpha.2) or choose another version on [GitHub Releases](https://github.com/bremsstrahlung-57/bob/releases). Preview versions are marked as pre-releases. Each download contains only the file manager.

| Platform | Download | How to start |
| --- | --- | --- |
| Windows x64 | `windows-x86_64.exe` | Run the downloaded executable. It has no publisher signature. |
| Linux x64 | `linux-x86_64.tar.gz` | Extract the archive and run `./bob`. Built on Ubuntu 24.04. |
| macOS Apple Silicon | `macos-arm64.zip` | Extract the ZIP and open Bob.app. |
| macOS Intel | `macos-x86_64.zip` | Extract the ZIP and open Bob.app. |

The macOS apps have ad hoc signatures and no Apple notarization. Your OS may block these downloads. Compare the file's SHA-256 digest with `SHA256SUMS.txt` in the same release using `Get-FileHash` on Windows, `sha256sum` on Linux or `shasum -a 256` on macOS.

A GPUI file manager for Windows, Linux and macOS. Bob opens the current directory by default. Pass a directory as the first argument to choose another location.

## Run

Use stable Rust with Cargo. Install Git on your PATH for repository status. Windows builds use the MSVC toolchain and Windows SDK. On macOS use Xcode with the Metal compiler. For Ubuntu see the desktop libraries in [.github/workflows/desktop.yml](.github/workflows/desktop.yml).

```sh
cargo run --locked --release -- .
```

## Browse

Double-click a folder to enter it or a file to open it with the system default app. Click a parent folder in the path bar to jump there. Click the current folder name to type a path. The copy icon copies the selected paths, or the current folder path when nothing is selected.

Right-click a file, folder or selection for actions and properties. Right-click empty space to create items, paste or change the view. Use **Sort by** or click a column heading to sort by name, Git status, type, modification time or size. Click again to reverse the order. Folders stay first. Narrow windows keep Modified in the menu.

**Open with** lists detected applications for the selected file or folder. On Windows, **Windows menu…** opens the Explorer menu, including available shell extensions. Bob shares file lists and cut or copy intent with Explorer through the Windows clipboard. Other platforms use a selection inside Bob.

Hold Ctrl and scroll up for larger icons or down for more detail. The bottom-right view button and **View** menu offer Details, List, Columns, and medium, large or extra-large icons. The icon views show previews for common image files.

Filter matches part of a name in the current directory, ignoring case. Hidden shows dotfiles and files with the Windows hidden attribute in gray.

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

## Git

The footer shows the branch and deletion count. **Changes** filters the current folder to existing entries with changes. **Repo root** opens the top of the working tree. A folder combines the status of entries below it. Partial means both staged and unstaged edits. Mixed means several statuses. Renames appear as a deletion and an addition. Bob only reads Git status. Refresh after changes from another program.

## File operations

Paste and Delete enter a queue in the current window. Pause, resume or cancel the running copy. Progress includes the current file's speed and estimated time left. Choose Replace, Skip or Keep both when a name exists. Apply to all repeats the choice for that batch. Replacing a folder replaces its entire contents.

Bob copies into a temporary folder before publishing the result. Copies stop at symbolic links, Windows reparse points and special files. A cross-volume move copies first, checks ordinary file contents, then sends the source to Trash. On failure, check both locations and Trash before retrying. Earlier completed items remain in place.

Undo and redo work per completed item in the current session. For a cross-volume move, undo the recycling first and the copy next. On macOS restore deleted items from Trash. Enable Hidden to inspect recovery files. Keep `.bob-history-*` folders and `.bob-trash-*.log` files while you need history. Replaced items and undone copies can take up disk space. Bob does not automatically recover interrupted operations after restart. See [recovery notes](docs/adr/0006-jobs.md).

## Checks

```sh
cargo test --workspace --locked
cargo test --locked large_folder -- --ignored --nocapture
```

The second command creates 10,000 temporary files and measures one directory scan with sorting and one name filter. It excludes file creation, rendering and Git. Use the same build profile, machine and directory contents when comparing runs.

On Windows, `cargo test --locked wheel_in_window -- --ignored` opens a temporary GPUI window to test wheel input.

## Versioning

Pushing a version tag starts [Publish Bob](.github/workflows/release.yml). The workflow checks the tagged version and changelog, then publishes only after every platform build succeeds. Tags with a pre-release suffix produce GitHub pre-releases. To publish an existing tag without moving it, run Publish Bob manually from the default branch and enter the tag. The workflow does not overwrite existing releases.

All packages inherit the version in the root Cargo.toml under `[workspace.package]`. Record changes under Unreleased in [CHANGELOG.md](CHANGELOG.md). For each release, move those notes to a dated version heading, update the workspace version and regenerate Cargo.lock with Cargo. The workspace tests check that the current version has a changelog entry. Git version tags use the form `vMAJOR.MINOR.PATCH`, with a suffix such as `-alpha.1` for previews.
