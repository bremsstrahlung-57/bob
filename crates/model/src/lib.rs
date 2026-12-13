use bob_core::{Entry, Repo};
use std::path::Path;
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Name,
    Git,
    Kind,
    Modified,
    Size,
}

impl Sort {
    pub const COLUMNS: [(Self, &'static str); 5] = [
        (Self::Name, "Name"),
        (Self::Git, "Git"),
        (Self::Kind, "Type"),
        (Self::Modified, "Modified"),
        (Self::Size, "Size"),
    ];

    pub fn order(self, visible: &mut [usize], rows: &[Entry], repo: &Repo, descending: bool) {
        // Scans already return rows in ascending name order.
        if self == Self::Name && !descending {
            return;
        }
        visible.sort_unstable_by(|&left, &right| {
            let a = &rows[left];
            let b = &rows[right];
            b.dir
                .cmp(&a.dir)
                .then_with(|| {
                    let ordering = match self {
                        Self::Name => left.cmp(&right),
                        Self::Size => a.bytes.cmp(&b.bytes),
                        Self::Kind => extension(a).cmp(extension(b)),
                        Self::Modified => a.modified.cmp(&b.modified),
                        Self::Git => repo.changes.get(&a.name).cmp(&repo.changes.get(&b.name)),
                    };
                    if descending {
                        ordering.reverse()
                    } else {
                        ordering
                    }
                })
                .then(left.cmp(&right))
        });
    }
}

fn extension(row: &Entry) -> &str {
    if row.dir {
        return "";
    }
    Path::new(&row.key)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
}

pub fn matching<'a>(
    rows: &'a [Entry],
    query: &'a str,
    hidden: bool,
    changes: Option<&'a Repo>,
) -> impl Iterator<Item = usize> + 'a {
    rows.iter()
        .enumerate()
        .filter(move |(_, r)| {
            (hidden || !r.hidden)
                && (query.is_empty() || r.key.contains(query))
                && changes.is_none_or(|repo| repo.changes.contains_key(&r.name))
        })
        .map(|(i, _)| i)
}
