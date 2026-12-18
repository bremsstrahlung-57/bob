use bob_core::Entry;
use bob_fs_backend::Backend;
use std::{io, ops::Index, path::Path, sync::Arc};

const PAGE: usize = 256;

struct Page {
    entries: Vec<Entry>,
    keys: crate::NameKeys,
}

impl Page {
    fn new(entries: Vec<Entry>) -> Arc<Self> {
        let mut keys = crate::NameKeys::default();
        for entry in &entries {
            keys.push(&entry.key);
        }
        Arc::new(Self { entries, keys })
    }
}

#[derive(Clone, Default)]
pub struct Rows {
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
    pub fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.pages.iter().flat_map(|page| page.entries.iter())
    }
}

impl Index<usize> for Rows {
    type Output = Entry;
    fn index(&self, index: usize) -> &Entry {
        &self.pages[index / PAGE].entries[index % PAGE]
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
            pages.push(Page::new(std::mem::replace(
                &mut page,
                Vec::with_capacity(PAGE),
            )));
            stopped = cancelled()
                || (pages.len().is_power_of_two()
                    && !publish(
                        Rows {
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
            pages.push(Page::new(page));
        }
        publish(
            Rows {
                pages: pages.into(),
                len,
            },
            true,
        );
    }
    Ok(())
}

impl Rows {
    pub fn order(
        &self,
        repo: &bob_core::Repo,
        query: &str,
        hidden: bool,
        changed: bool,
        sort: crate::Sort,
        descending: bool,
    ) -> (Vec<usize>, Vec<usize>) {
        let _span = bob_core::trace::span("filter_sort");
        let mut visible = self
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                (hidden || !entry.hidden)
                    && (query.is_empty() || entry.key.contains(query))
                    && (!changed || repo.changes.contains_key(&entry.name))
            })
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        sort.order_with(&mut visible, self, repo, descending, |i| {
            self.pages[i / PAGE].keys.get(i % PAGE)
        });
        let mut positions = vec![usize::MAX; self.len];
        for (position, &id) in visible.iter().enumerate() {
            positions[id] = position;
        }
        (visible, positions)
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
        assert_eq!(updates[2].0[PAGE].name, PAGE.to_string());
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
