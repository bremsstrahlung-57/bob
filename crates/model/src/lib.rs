mod stream;
use bob_core::{Entry, Repo};
use std::path::Path;
pub use stream::{Rows, stream};

#[derive(Default)]
struct NameKeys {
    bytes: Vec<u8>,
    ends: Vec<u32>,
}

impl NameKeys {
    fn count(&mut self, n: usize) {
        self.bytes.push(n.min(255) as u8);
        if n >= 255 {
            self.bytes.extend_from_slice(&(n as u32).to_be_bytes());
        }
    }
    fn push(&mut self, name: &str) {
        let mut rest = name.as_bytes();
        while let Some((&byte, tail)) = rest.split_first() {
            if !byte.is_ascii_digit() {
                self.bytes.push(byte);
                rest = tail;
                continue;
            }
            // Compare significant digit counts first, without parsing a bounded integer.
            let len = rest.iter().take_while(|c| c.is_ascii_digit()).count();
            let digits = &rest[..len];
            let zeros = digits.iter().take_while(|&&c| c == b'0').count();
            self.bytes.push(b'0');
            self.count(len - zeros);
            self.bytes.extend_from_slice(&digits[zeros..]);
            self.count(zeros);
            rest = &rest[len..];
        }
        self.ends.push(self.bytes.len().try_into().unwrap());
    }

    fn get(&self, index: usize) -> &[u8] {
        let start = if index == 0 { 0 } else { self.ends[index - 1] };
        &self.bytes[start as usize..self.ends[index] as usize]
    }
}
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

    pub fn order<T: std::ops::Index<usize, Output = Entry> + ?Sized>(
        self,
        visible: &mut [usize],
        rows: &T,
        repo: &Repo,
        descending: bool,
    ) {
        let mut keys = NameKeys::default();
        if let Some(&last) = visible.iter().max() {
            for i in 0..=last {
                keys.push(&rows[i].key);
            }
        }
        self.order_with(visible, rows, repo, descending, |i| keys.get(i))
    }

    fn order_with<'a, T: std::ops::Index<usize, Output = Entry> + ?Sized>(
        self,
        visible: &mut [usize],
        rows: &T,
        repo: &Repo,
        descending: bool,
        key: impl Fn(usize) -> &'a [u8],
    ) {
        visible.sort_unstable_by(|&left, &right| {
            let a = &rows[left];
            let b = &rows[right];
            let by_name = || key(left).cmp(key(right)).then_with(|| a.path.cmp(&b.path));
            b.dir
                .cmp(&a.dir)
                .then_with(|| {
                    let ordering = match self {
                        Self::Name => by_name(),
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
                .then_with(by_name)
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
