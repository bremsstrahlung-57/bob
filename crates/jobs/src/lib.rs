use std::{
    fs, io,
    path::{Path, PathBuf},
};
pub fn destination(parent: &Path, name: &str) -> io::Result<PathBuf> {
    if Path::new(name).file_name() != Some(name.as_ref())
        || name.is_empty()
        || cfg!(windows) && name.contains(':')
    {
        return Err(io::Error::other("Enter a single file or folder name"));
    }
    Ok(parent.join(name))
}

pub fn copy(source: &Path, target: &Path) -> io::Result<()> {
    if target
        .parent()
        .unwrap()
        .canonicalize()?
        .starts_with(source.canonicalize()?)
    {
        return Err(io::Error::other("Choose a destination outside the source"));
    }
    copy_item(source, target)
}

fn copy_item(source: &Path, target: &Path) -> io::Result<()> {
    let info = source.symlink_metadata()?;
    if info.is_dir() {
        fs::create_dir(target)?;
        for item in fs::read_dir(source)? {
            let item = item?;
            copy_item(&item.path(), &target.join(item.file_name()))?;
        }
    } else if info.is_file() {
        let mut input = fs::File::open(source)?;
        let mut output = fs::File::create_new(target)?;
        output.set_permissions(info.permissions())?;
        io::copy(&mut input, &mut output)?;
    } else {
        return Err(io::Error::other(format!(
            "Cannot copy link or special file {}",
            source.display()
        )));
    }
    Ok(())
}
