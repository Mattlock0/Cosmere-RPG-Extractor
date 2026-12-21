//! Optional CLI progress on stderr. Library calls are quiet by default.
use std::{
    cell::RefCell,
    collections::HashSet,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

thread_local! {
    static OUTPUTS: RefCell<Option<HashSet<PathBuf>>> = const { RefCell::new(None) };
}

pub fn enable() {
    OUTPUTS.replace(Some(HashSet::new()));
}

pub fn finish() -> usize {
    OUTPUTS.take().map_or(0, |files| files.len())
}

pub fn written(path: &Path) {
    OUTPUTS.with_borrow_mut(|files| {
        if let Some(files) = files {
            files.insert(path.to_owned());
        }
    });
}

pub fn write(path: impl AsRef<Path>, data: impl AsRef<[u8]>) -> io::Result<()> {
    std::fs::write(&path, data)?;
    written(path.as_ref());
    Ok(())
}

struct Stage<'a> {
    label: &'a str,
    total: Option<usize>,
    completed: usize,
    last: Instant,
    enabled: bool,
    finished: bool,
}

impl<'a> Stage<'a> {
    fn new(label: &'a str, total: Option<usize>) -> Self {
        let now = Instant::now();
        let stage = Self {
            label,
            total,
            completed: 0,
            last: now,
            enabled: io::stderr().is_terminal() && OUTPUTS.with_borrow(Option::is_some),
            finished: false,
        };
        stage.draw(false);
        stage
    }

    fn draw(&self, end: bool) {
        if !self.enabled {
            return;
        }
        let progress = self.total.map_or_else(String::new, |total| {
            let filled = if total == 0 {
                20
            } else {
                self.completed * 20 / total
            };
            format!(
                " [{}{}] {}/{}",
                "=".repeat(filled),
                " ".repeat(20 - filled),
                self.completed,
                total
            )
        });
        let status = if end && !self.finished {
            " (interrupted)"
        } else {
            ""
        };
        let mut stderr = io::stderr().lock();
        let prefix = if self.total.is_some() { "\r" } else { "" };
        let suffix = if end || self.total.is_none() {
            "\n"
        } else {
            ""
        };
        let _ = write!(
            stderr,
            "{prefix}{}{progress}{status}   {suffix}",
            self.label
        );
        let _ = stderr.flush();
    }

    fn update(&mut self, completed: usize) {
        self.completed = completed;
        let interval = Duration::from_millis(150);
        if self.enabled && self.last.elapsed() >= interval {
            self.draw(false);
            self.last = Instant::now();
        }
    }

    fn finish(&mut self) {
        self.finished = true;
        self.draw(true);
    }
}

impl Drop for Stage<'_> {
    fn drop(&mut self) {
        if !self.finished {
            self.draw(true);
        }
    }
}

/// Report completed units as an exact-size iterator is consumed.
pub fn track<'a, I: IntoIterator>(label: &'a str, items: I) -> impl Iterator<Item = I::Item> + 'a
where
    I::IntoIter: 'a,
{
    let mut items = items.into_iter();
    let (lower, upper) = items.size_hint();
    let mut stage = Stage::new(label, upper.filter(|&n| n == lower));
    let mut started = false;
    std::iter::from_fn(move || {
        if stage.finished {
            return None;
        }
        if started {
            stage.update(stage.completed + 1);
        }
        started = true;
        let next = items.next();
        if next.is_none() {
            stage.finish();
        }
        next
    })
}

#[test]
fn tracked_iteration_preserves_items_and_empty_ranges() {
    assert_eq!(track("test", 2..5).collect::<Vec<_>>(), vec![2, 3, 4]);
    assert_eq!(track("empty", Vec::<u32>::new()).next(), None);
}

#[test]
fn counts_distinct_successful_outputs_per_run() {
    enable();
    written(Path::new("a.md"));
    written(Path::new("a.md"));
    written(Path::new("b.md"));
    assert!(write("", "invalid").is_err());
    assert_eq!(finish(), 2);
    enable();
    assert_eq!(finish(), 0);
}
