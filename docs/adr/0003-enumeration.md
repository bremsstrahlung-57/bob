# Read Windows directory records in growing batches

Use GetFileInformationByHandleEx with FileFullDirectoryInfo and a reusable thread-local buffer growing from 4 KiB to 64 KiB. See the [measurement protocol](../PERF.md) for the small-folder acceptance criteria. Keep std as the reference, the fallback if the initial search fails and the default on other platforms. Never restart a partly delivered scan silently. Keep native path units separate from display strings. Reuse the existing windows package and its FileSystem bindings. No package version or license change.
