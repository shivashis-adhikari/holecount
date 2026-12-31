//! Holecount's engine: survey files, tables, text coding, findings and reports. No interface.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

pub mod answer;
pub mod app;
pub mod coding;
pub mod data;
pub mod docs;
pub mod export;
pub mod findings;
pub mod model;
pub mod quality;
pub mod report;
pub mod sav;
pub mod sheet;
pub mod speech;
pub mod stats;
pub mod store;
pub mod tables;
pub mod talk;
pub mod text;
pub mod vars;

/// Why something couldn't be done, as a code. The interface has the words for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem(pub &'static str);

impl From<std::io::Error> for Problem {
    fn from(e: std::io::Error) -> Self {
        Self(match e.kind() {
            std::io::ErrorKind::NotFound => "gone",
            std::io::ErrorKind::PermissionDenied => "denied",
            _ => "disk",
        })
    }
}
impl From<rusqlite::Error> for Problem {
    fn from(e: rusqlite::Error) -> Self {
        eprintln!("{e}");
        Self("disk")
    }
}

/// A regular expression that is compiled once.
#[macro_export]
macro_rules! re {
    ($pattern:expr) => {{
        static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new($pattern).unwrap());
        &*RE
    }};
}

/// Does the work on several threads and keeps the order.
pub(crate) fn each<T: Sync, R: Send>(items: &[T], threads: usize, work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(items.iter().map(|_| None).collect::<Vec<Option<R>>>());
    std::thread::scope(|s| {
        for _ in 0..threads.min(items.len()) {
            s.spawn(|| while let i = next.fetch_add(1, Ordering::Relaxed) && i < items.len() {
                let r = work(&items[i]);
                done.lock().unwrap()[i] = Some(r);
            });
        }
    });
    done.into_inner().unwrap().into_iter().flatten().collect()
}
pub(crate) fn cores() -> usize {
    std::thread::available_parallelism().map_or(4, usize::from)
}
