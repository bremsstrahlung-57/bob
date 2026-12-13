use bob_core::Entry;
use bob_fs_backend::Backend;
use std::{io, ops::Index, path::Path, sync::Arc};

const PAGE: usize = 256;

#[derive(Clone, Default)]
pub struct Rows {
    pages: Arc<[Arc<[Entry]>]>,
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
        self.pages.iter().flat_map(|page| page.iter())
    }
}

impl Index<usize> for Rows {
    type Output = Entry;
    fn index(&self, index: usize) -> &Entry {
        &self.pages[index / PAGE][index % PAGE]
    }
}

pub fn stream(
    backend: &dyn Backend,
    folder: &Path,
    mut publish: impl FnMut(Rows, bool) -> bool,
    mut cancelled: impl FnMut() -> bool,
) -> io::Result<()> {
    let _scan = bob_core::trace::span("stream");
    let mut pages: Vec<Arc<[Entry]>> = Vec::new();
    let mut page = Vec::with_capacity(PAGE);
    let mut len = 0;
    let mut stopped = false;
    backend.visit(folder, &mut |row| {
        page.push(row);
        len += 1;
        if page.len() == PAGE {
            pages.push(std::mem::replace(&mut page, Vec::with_capacity(PAGE)).into());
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
            pages.push(page.into());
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
        sort.order(&mut visible, self, repo, descending);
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
