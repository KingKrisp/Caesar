// A checkpoint resumes before a paragraph, not in the middle of a shaped line.
// The first (incomplete) page is only a scratch surface and is never returned.
use super::*;
use serde::{Deserialize, Serialize};
use std::hash::{Hash, Hasher};
use std::io::Write;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(crate) struct Checkpoint {
    pub offset: usize,
    pub y: i32,
    pub margin: i32,
}

#[derive(Clone, Debug)]
pub(crate) struct Window {
    pub parent: usize,
    pub resume: Option<Checkpoint>,
    pub target: usize,
    pub stop: Option<Checkpoint>,
    pub carry: Vec<Page>,
    pub points: Vec<Checkpoint>,
    pub last: usize,
}

pub(super) struct Section {
    pub index: usize,
    pub tree: XmlTree,
    pub styles: StyleSheet,
    pub parent: Option<usize>,
    pub points: Vec<Checkpoint>,
    path: Option<PathBuf>,
    dirty: bool,
    pub tail: Option<(Checkpoint, Page)>,
}

impl Section {
    pub fn new(index: usize, tree: XmlTree, styles: StyleSheet, key: Option<u64>) -> Self {
        // Only interrupt normal block flow. Tables, lists and other nested
        // formatting contexts require more state than a vertical position.
        let parent = tree
            .root()
            .descendants()
            .filter(|n| matches!(n.tag_name(), Some("body" | "div" | "section" | "article")))
            .find(|n| {
                n.children()
                    .filter(|c| c.tag_name() == Some("p"))
                    .take(64)
                    .count()
                    == 64
                    && n.ancestor_elements().all(|a| {
                        matches!(
                            a.tag_name(),
                            None | Some("html" | "body" | "div" | "section" | "article")
                        )
                    })
            })
            .map(|n| n.offset());
        let path = key
            .filter(|_| parent.is_some())
            .map(|k| PathBuf::from(".layout-cache").join(format!("{k:016x}.json")));
        let points = path
            .as_ref()
            .and_then(|p| {
                if fs::metadata(p).ok()?.len() > 65536 {
                    return None;
                }
                let (sum, data): (u64, Vec<Checkpoint>) =
                    serde_json::from_slice(&fs::read(p).ok()?).ok()?;
                (data.len() <= 1024
                    && checksum(&data) == sum
                    && data.windows(2).all(|w| w[0].offset < w[1].offset))
                .then_some(data)
            })
            .unwrap_or_default();
        Self {
            index,
            tree,
            styles,
            parent,
            path,
            points,
            dirty: false,
            tail: None,
        }
    }

    pub fn window(&self, target: usize, restart: bool) -> Option<Window> {
        let i = self.points.partition_point(|p| p.offset < target);
        let resume = if restart || i < 2 {
            None
        } else {
            Some(self.points[i - 2])
        };
        Some(Window {
            parent: self.parent?,
            resume,
            target,
            stop: None,
            carry: vec![],
            points: vec![],
            last: 0,
        })
    }

    pub fn record(&mut self, points: Vec<Checkpoint>) {
        for point in points {
            if self.points.len() >= 1024 {
                break;
            }
            let i = self.points.partition_point(|p| p.offset < point.offset);
            if self.points.get(i).map(|p| p.offset) != Some(point.offset) {
                self.points.insert(i, point);
                self.dirty = true;
            }
        }
    }
}

fn checksum(points: &[Checkpoint]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for p in points {
        (p.offset, p.y, p.margin).hash(&mut h);
    }
    h.finish()
}

impl Drop for Section {
    fn drop(&mut self) {
        // Batch writes on close/reflow. A cache miss is always safe.
        if !self.dirty {
            return;
        }
        let Some(path) = &self.path else { return };
        let dir = path.parent().unwrap();
        if fs::create_dir_all(dir).is_err() {
            return;
        }
        let Ok(bytes) = serde_json::to_vec(&(checksum(&self.points), &self.points)) else {
            return;
        };
        if bytes.len() > 65536 {
            return;
        }
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        let Ok(mut file) = File::options().write(true).create_new(true).open(&tmp) else {
            return;
        };
        if file.write_all(&bytes).is_err() || fs::rename(&tmp, path).is_err() {
            fs::remove_file(tmp).ok();
            return;
        }
        if let Ok(entries) = fs::read_dir(dir) {
            let mut files: Vec<_> = entries
                .flatten()
                .filter(|e| {
                    let p = e.path();
                    p.extension().is_some_and(|x| x == "json")
                        && p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| {
                            s.len() == 16 && s.bytes().all(|c| c.is_ascii_hexdigit())
                        })
                })
                .collect();
            if files.len() > 64 {
                files.sort_by_cached_key(|e| e.metadata().and_then(|m| m.modified()).ok());
                for entry in &files[..files.len() - 64] {
                    fs::remove_file(entry.path()).ok();
                }
            }
        }
    }
}
