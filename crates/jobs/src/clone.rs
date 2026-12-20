use super::*;
use std::os::windows::{
    fs::{FileTimesExt, MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
use windows::{
    Win32::{
        Foundation::{ERROR_HANDLE_EOF, HANDLE},
        Storage::FileSystem::*,
        System::{
            IO::DeviceIoControl,
            Ioctl::{DUPLICATE_EXTENTS_DATA, FSCTL_DUPLICATE_EXTENTS_TO_FILE},
            SystemServices::FILE_SUPPORTS_BLOCK_REFCOUNTING,
        },
    },
    core::HSTRING,
};

// Clone only ordinary data streams. CopyFileExW handles special attributes and extra streams.
pub(super) fn try_clone(
    source: &Path,
    target: &Path,
    info: &fs::Metadata,
    progress: &mut Progress<'_>,
) -> io::Result<bool> {
    if info.len() < 1024 * 1024
        || info.file_attributes() & !(FILE_ATTRIBUTE_NORMAL.0 | FILE_ATTRIBUTE_ARCHIVE.0) != 0
    {
        return Ok(false);
    }
    let Ok(input) = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .open(source)
    else {
        return Ok(false);
    };
    let handle = HANDLE(input.as_raw_handle());
    let mut flags = 0;
    // The open source handle and stream buffer remain valid through these synchronous calls.
    unsafe {
        if GetVolumeInformationByHandleW(handle, None, None, None, Some(&mut flags), None).is_err()
            || flags & FILE_SUPPORTS_BLOCK_REFCOUNTING == 0
        {
            return Ok(false);
        }
        let mut stream = WIN32_FIND_STREAM_DATA::default();
        let Ok(search) = FindFirstStreamW(
            &HSTRING::from(source.canonicalize()?.as_os_str()),
            FindStreamInfoStandard,
            (&raw mut stream).cast(),
            None,
        ) else {
            return Ok(false);
        };
        let next = FindNextStreamW(search, (&raw mut stream).cast());
        let _ = FindClose(search);
        if !next.is_err_and(|e| e.code() == ERROR_HANDLE_EOF.to_hresult()) {
            return Ok(false);
        }
    }
    let metadata = input.metadata()?;
    let mut output = fs::File::create_new(target)?;
    let result = (|| -> io::Result<bool> {
        use std::io::{Seek, SeekFrom};
        let len = metadata.len();
        output.set_len(len)?;
        let mut offset = 0;
        // A 64 KiB boundary also works for volumes with smaller clusters.
        let aligned = len / 65536 * 65536;
        while offset < aligned {
            let bytes = (aligned - offset).min(1 << 30);
            let data = DUPLICATE_EXTENTS_DATA {
                FileHandle: handle,
                SourceFileOffset: offset as i64,
                TargetFileOffset: offset as i64,
                ByteCount: bytes as i64,
            };
            let mut returned = 0;
            // Both files stay open. Unsupported and cross-volume clones fall back to normal copying.
            if unsafe {
                DeviceIoControl(
                    HANDLE(output.as_raw_handle()),
                    FSCTL_DUPLICATE_EXTENTS_TO_FILE,
                    Some((&raw const data).cast()),
                    size_of_val(&data) as u32,
                    None,
                    0,
                    Some(&mut returned),
                    None,
                )
            }
            .is_err()
            {
                return Ok(false);
            }
            offset += bytes;
            progress(offset, len)?;
        }
        if offset < len {
            let mut input = &input;
            input.seek(SeekFrom::Start(offset))?;
            output.seek(SeekFrom::Start(offset))?;
            if io::copy(&mut input, &mut output)? != len - offset {
                return Err(io::Error::other("Source changed during clone"));
            }
            progress(len, len)?;
        }
        output.set_times(
            fs::FileTimes::new()
                .set_created(metadata.created()?)
                .set_modified(metadata.modified()?)
                .set_accessed(metadata.accessed()?),
        )?;
        Ok(true)
    })();
    drop(output);
    if matches!(result, Ok(false)) {
        fs::remove_file(target)?
    }
    result
}
