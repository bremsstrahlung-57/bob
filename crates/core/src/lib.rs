pub mod trace;
use std::{collections::HashMap, path::PathBuf};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub key: String,
    pub dir: bool,
    pub hidden: bool,
    pub bytes: Option<u64>,
    pub modified: Option<std::time::SystemTime>,
}

#[derive(Default, Debug)]
pub struct Repo {
    pub root: Option<PathBuf>,
    pub branch: String,
    pub changes: HashMap<String, String>,
    pub deleted: usize,
}
