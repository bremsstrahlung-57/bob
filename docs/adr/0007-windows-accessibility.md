# Windows file list accessibility

Proposed. A previous development build returned no list items to UI Automation. That observation is not release evidence. A release inspection is pending.

Expose the list through a Windows UI Automation fragment provider at the GPUI window. Use selection and virtualized item patterns so a screen reader can request an item without creating one million controls. Resolve the row against the current folder generation and stable row ID. Reject stale items after navigation. Report selection, focus and structure changes on the UI thread.

Check the release binary with Accessibility Insights and Narrator. Verify list count, item name and type, arrow navigation, multi-selection, search result changes, scrolling an offscreen item into view and opening a folder. Compare startup memory and idle wakeups before accepting a provider.
