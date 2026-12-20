# Windows file list accessibility

Proposed. The [release inspection](https://github.com/bremsstrahlung-57/bob/actions/runs/50637356838/job/156249522963) found zero UI Automation descendants and zero list or data items on each launch of the 10,000-entry fixture. The queries ran after startup, before changing visibility.

Expose the list through a Windows UI Automation fragment provider at the GPUI window. Use selection and virtualized item patterns so a screen reader can request an item without creating one million controls. Resolve the row against the current folder generation and stable row ID. Reject stale items after navigation. Report selection, focus and structure changes on the UI thread.

Check the release binary with Accessibility Insights and Narrator. Verify list count, item name and type, arrow navigation, multi-selection, search result changes, scrolling an offscreen item into view and opening a folder. Compare startup memory and idle wakeups before accepting a provider.
