# Isolated Windows checks

Use a disposable Windows account with two dedicated NTFS VHDX volumes, S and T. Confirm separate physical backing devices in Disk Management for the device scheduling test. Do not use real clipboard data, user files or existing trash entries. Record OS, application versions, drive letters, filesystem and backing device. Follow [the measurement protocol](PERF.md) for every timing comparison.

## Live tests

1. Create S:\in with two uniquely named files, one Unicode, and a nested folder. Record names, sizes and SHA-256 digests. Use fresh empty destinations for each case.
2. In Bob select the two files, Copy and paste into Explorer on S. Verify both destinations and originals. Repeat with Cut. Verify originals disappear only after paste. Reverse the application roles and repeat both cases. Check that the next paste does not repeat a completed cut.
3. Delete a disposable file in Bob. Find it by its original path in Explorer Recycle Bin and restore. Verify bytes and location. Repeat with Bob Undo instead of Explorer Restore. Repeat after creating a different file at the old path. Undo must refuse to overwrite it.
4. Copy the nested folder from S to T using Bob. Compare every digest and relative path, including empty folders. Move another copy from S to T. Confirm the source is recycled only after verification. Undo twice and check both volumes after each step. Disconnect T during a separate copy and verify S remains intact.

## Copy timing

Build the command-line transfer with cargo build --release --locked -p bob-jobs --example transfer. Prepare a 10,000,000,000-byte file of non-sparse data and a separate tree of 100,000 4096-byte files. Check allocated size and disable compression and deduplication. Use S to S and S to T, with an empty destination per run. Retain raw start, finish, bytes, application, cache state, failures and verification results.

- Run target/release/examples/transfer.exe SOURCE DESTINATION. It reports elapsed nanoseconds up to publication and verifies file contents afterward.
- Run robocopy SOURCE_DIRECTORY EMPTY_DIRECTORY /E /R:0 /W:0 /COPY:DAT for each isolated fixture. Reject exit codes 8 or higher and verify all outputs.
- In Explorer and File Pilot start timing at Paste and stop at completion. Record a screen capture and check the final names and contents. Keep these end-to-end times separate from internal command timings.

Report decimal MB/s and files/s, median and quartiles. Include the overhead of journaling in Bob. Label any cloned extents separately. Do not infer disk bandwidth from cloned bytes.
