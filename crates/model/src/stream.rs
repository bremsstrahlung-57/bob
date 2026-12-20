use bob_core::{Entry, Repo};
use bob_fs_backend::Backend;
use rayon::prelude::*;
use std::{
    io,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

const PAGE: usize = 256;
#[derive(Default)]
struct Page {
    lower: String,
    ends: Vec<u32>,
    originals: std::collections::HashMap<usize, PathBuf>,
    keys: crate::NameKeys,
    sizes: Vec<u64>,
    times: Vec<Option<SystemTime>>,
    flags: Vec<u8>,
}
impl Page {
    fn new(entries: Vec<Entry>, _folder: &Path) -> Arc<Self> {
        let mut page = Self::default();
        for (i, row) in entries.into_iter().enumerate() {
            page.keys.push(&row.key);
            page.lower.push_str(&row.key);
            page.ends.push(page.lower.len().try_into().unwrap());
            if row.path.file_name() != Some(row.key.as_ref()) {
                page.originals
                    .insert(i, row.path.file_name().unwrap().into());
            }
            page.times.push(row.modified);
            page.sizes.push(row.bytes.unwrap_or_default());
            page.flags
                .push(row.dir as u8 | (row.hidden as u8) << 1 | (row.bytes.is_some() as u8) << 2);
        }
        page.lower.shrink_to_fit();
        page.keys.bytes.shrink_to_fit();
        Arc::new(page)
    }
    fn key(&self, i: usize) -> &str {
        let start = if i == 0 { 0 } else { self.ends[i - 1] as usize };
        &self.lower[start..self.ends[i] as usize]
    }
    fn name(&self, i: usize) -> &str {
        self.originals
            .get(&i)
            .and_then(|p| p.file_name()?.to_str())
            .unwrap_or_else(|| self.key(i))
    }
    fn size(&self, i: usize) -> Option<u64> {
        (self.flags[i] & 4 != 0).then_some(self.sizes[i])
    }
}

#[derive(Clone, Default)]
pub struct Rows {
    folder: Arc<PathBuf>,
    pages: Arc<[Arc<Page>]>,
    len: usize,
}
impl Rows {
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn entry(&self, index: usize) -> Entry {
        let p = &self.pages[index / PAGE];
        let i = index % PAGE;
        let key = p.key(i).to_owned();
        let path = self.folder.join(
            p.originals
                .get(&i)
                .map_or(Path::new(&key), PathBuf::as_path),
        );
        Entry {
            name: path.file_name().unwrap().to_string_lossy().into_owned(),
            path,
            key,
            dir: p.flags[i] & 1 != 0,
            hidden: p.flags[i] & 2 != 0,
            bytes: p.size(i),
            modified: p.times[i],
        }
    }
    pub fn storage(&self) -> usize {
        self.folder.capacity()
            + self
                .pages
                .iter()
                .map(|p| {
                    size_of::<Page>()
                        + size_of::<Arc<Page>>()
                        + 2 * size_of::<usize>()
                        + p.lower.capacity()
                        + p.ends.capacity() * 4
                        + p.keys.bytes.capacity()
                        + p.keys.ends.capacity() * 4
                        + p.sizes.capacity() * 8
                        + p.times.capacity() * size_of::<Option<SystemTime>>()
                        + p.flags.capacity()
                        + p.originals.capacity() * size_of::<(usize, PathBuf)>()
                        + p.originals
                            .values()
                            .map(|path| path.capacity())
                            .sum::<usize>()
                })
                .sum::<usize>()
    }
}

pub fn stream(
    backend: &dyn Backend,
    folder: &Path,
    mut publish: impl FnMut(Rows, bool) -> bool,
    mut cancelled: impl FnMut() -> bool,
) -> io::Result<()> {
    let _scan = bob_core::trace::span("stream");
    let mut pages = Vec::new();
    let mut page = Vec::with_capacity(PAGE);
    let mut len = 0;
    let mut stopped = false;
    backend.visit(folder, &mut |row| {
        page.push(row);
        len += 1;
        if page.len() == PAGE {
            pages.push(Page::new(
                std::mem::replace(&mut page, Vec::with_capacity(PAGE)),
                folder,
            ));
            stopped = cancelled()
                || (pages.len().is_power_of_two()
                    && !publish(
                        Rows {
                            folder: Arc::new(folder.to_owned()),
                            pages: pages.clone().into(),
                            len,
                        },
                        false,
                    ));
        }
        !stopped
    })?;
    if !stopped && !cancelled() {
        if !page.is_empty() {
            pages.push(Page::new(page, folder));
        }
        publish(
            Rows {
                folder: Arc::new(folder.to_owned()),
                pages: pages.into(),
                len,
            },
            true,
        );
    }
    Ok(())
}

impl Rows {
    pub fn filter(
        &self,
        repo: &Repo,
        query: &str,
        hidden: bool,
        changed: bool,
        cancelled: impl Fn() -> bool,
    ) -> Option<Vec<usize>> {
        let finder = memchr::memmem::Finder::new(query);
        let mut ids = Vec::new();
        for (n, p) in self.pages.iter().enumerate() {
            if cancelled() {
                return None;
            }
            let mut add = |i: usize| {
                if (hidden || p.flags[i] & 2 == 0)
                    && (!changed || repo.changes.contains_key(p.name(i)))
                {
                    ids.push(n * PAGE + i)
                }
            };
            if query.is_empty() {
                for i in 0..p.ends.len() {
                    add(i)
                }
            } else {
                let mut start = 0;
                while let Some(hit) = finder.find(&p.lower.as_bytes()[start..]) {
                    let pos = start + hit;
                    let i = p.ends.partition_point(|&end| end as usize <= pos);
                    start = p.ends[i] as usize;
                    if pos + query.len() <= start {
                        add(i)
                    }
                }
            }
        }
        Some(ids)
    }

    pub fn order(
        &self,
        repo: &Repo,
        query: &str,
        hidden: bool,
        changed: bool,
        sort: crate::Sort,
        descending: bool,
    ) -> (Vec<usize>, Vec<usize>) {
        self.order_until(repo, query, (hidden, changed), sort, descending, || false)
            .unwrap()
    }
    pub fn order_until(
        &self,
        repo: &Repo,
        query: &str,
        (hidden, changed): (bool, bool),
        sort: crate::Sort,
        descending: bool,
        cancelled: impl Fn() -> bool,
    ) -> Option<(Vec<usize>, Vec<usize>)> {
        let _span = bob_core::trace::span("filter_sort");
        let mut visible = self.filter(repo, query, hidden, changed, &cancelled)?;
        visible.par_sort_unstable_by(|&left, &right| {
            use crate::Sort::*;
            let (a, i) = (&self.pages[left / PAGE], left % PAGE);
            let (b, j) = (&self.pages[right / PAGE], right % PAGE);
            let name = || {
                a.keys
                    .get(i)
                    .cmp(b.keys.get(j))
                    .then_with(|| a.name(i).cmp(b.name(j)))
            };
            (b.flags[j] & 1)
                .cmp(&(a.flags[i] & 1))
                .then_with(|| {
                    let cmp = match sort {
                        Name => name(),
                        Git => repo
                            .changes
                            .get(a.name(i))
                            .cmp(&repo.changes.get(b.name(j))),
                        Kind if a.flags[i] & 1 != 0 => std::cmp::Ordering::Equal,
                        Kind => Path::new(a.key(i))
                            .extension()
                            .cmp(&Path::new(b.key(j)).extension()),
                        Size => a.size(i).cmp(&b.size(j)),
                        Modified => a.times[i].cmp(&b.times[j]),
                    };
                    if descending { cmp.reverse() } else { cmp }
                })
                .then_with(name)
        });
        if cancelled() {
            return None;
        }
        let mut positions = vec![usize::MAX; self.len];
        for (position, &id) in visible.iter().enumerate() {
            positions[id] = position
        }
        Some((visible, positions))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use bob_fs_backend::Mock;
    fn fixture() -> Mock {
        Mock(
            (0..(PAGE * 2 + 1))
                .map(|id| Entry {
                    path: id.to_string().into(),
                    name: id.to_string(),
                    key: id.to_string(),
                    bytes: None,
                    modified: None,
                    hidden: false,
                    dir: false,
                })
                .collect(),
        )
    }
    #[test]
    fn natural_order_across_pages() {
        let mut input = fixture();
        input.0[10].dir = true;
        for (i, name) in [
            (0, "été10.txt"),
            (2, "Été2.txt"),
            (3, "été02.txt"),
            (PAGE, "été10000000000000000000000000.txt"),
            (PAGE + 1, "été9.txt"),
        ] {
            input.0[i].name = name.into();
            input.0[i].key = name.to_lowercase();
        }
        stream(
            &input,
            &std::env::temp_dir(),
            |rows, done| {
                let order = |sort, desc| {
                    rows.order(&Default::default(), "été", false, false, sort, desc)
                        .0
                };
                let mut ids = vec![2, 3, 0];
                if rows.len() > PAGE {
                    ids = vec![2, 3, PAGE + 1, 0, PAGE];
                }
                assert_eq!(order(crate::Sort::Name, false), ids);
                assert_eq!(order(crate::Sort::Size, true), ids);
                ids.reverse();
                assert_eq!(order(crate::Sort::Name, true), ids);
                if done {
                    let (all, positions) = rows.order(
                        &Default::default(),
                        "",
                        false,
                        false,
                        crate::Sort::Name,
                        false,
                    );
                    assert_eq!(all[0], 10);
                    assert_eq!(all[positions[PAGE]], PAGE);
                }
                true
            },
            || false,
        )
        .unwrap();
    }
    #[test]
    fn pages_survive_later_updates() {
        let mut updates = Vec::new();
        stream(
            &fixture(),
            &std::env::temp_dir(),
            |rows, done| {
                updates.push((rows, done));
                true
            },
            || false,
        )
        .unwrap();
        assert_eq!(
            updates
                .iter()
                .map(|(rows, done)| (rows.len(), *done))
                .collect::<Vec<_>>(),
            [(PAGE, false), (2 * PAGE, false), (2 * PAGE + 1, true)]
        );
        assert!(Arc::ptr_eq(&updates[0].0.pages[0], &updates[2].0.pages[0]));
        assert_eq!(updates[2].0.entry(PAGE).name, PAGE.to_string());
    }
    #[test]
    fn search_respects_boundaries_and_cancel() {
        let mut input = fixture();
        input.0[0].key = "abc".into();
        input.0[1].key = "def".into();
        input.0[2].key = "abcabc".into();
        stream(
            &input,
            Path::new("."),
            |rows, _| {
                let repo = Repo::default();
                assert_eq!(
                    rows.filter(&repo, "cd", true, false, || false).unwrap(),
                    Vec::<usize>::new()
                );
                assert_eq!(
                    rows.filter(&repo, "abc", true, false, || false).unwrap(),
                    [0, 2]
                );
                assert!(rows.filter(&repo, "abc", true, false, || true).is_none());
                true
            },
            || false,
        )
        .unwrap();
    }
    #[test]
    fn stop_at_first_page() {
        let mut count = 0;
        stream(
            &fixture(),
            &std::env::temp_dir(),
            |_, done| {
                assert!(!done);
                count += 1;
                false
            },
            || false,
        )
        .unwrap();
        assert_eq!(count, 1);
    }
}
