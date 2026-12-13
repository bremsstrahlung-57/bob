# Use large-fetch Win32 enumeration for Windows folders

The [flat directory comparison](../PERF.md) favors FindFirstFileExW with large fetch. Keep std as the reference, the fallback if the initial search fails and the default on other platforms. Never restart a partly delivered scan silently. Keep native path units separate from display strings. Reuse the existing windows package and its FileSystem bindings. No package version or license change.
