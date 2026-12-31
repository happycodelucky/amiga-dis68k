//! Turns names from a disk into safe paths on this computer.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Hands out paths, each of them once.
///
/// Two names on a disk can differ only in case, which macOS and Windows treat
/// as the same file.
#[derive(Default)]
pub struct PathAllocator {
    used: HashSet<String>,
}

impl PathAllocator {
    pub fn new() -> Self {
        Self::default()
    }

    /// A path for this name. If it is taken, `~2` or the next free number goes
    /// before the extension.
    pub fn allocate(&mut self, name: &str) -> PathBuf {
        let path = sanitize(name);
        let mut candidate = path.clone();
        let mut number = 2;
        while !self.used.insert(candidate.to_string_lossy().to_lowercase()) {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            let extension = path
                .extension()
                .map(|extension| format!(".{}", extension.to_string_lossy()))
                .unwrap_or_default();
            candidate = path.with_file_name(format!("{stem}~{number}{extension}"));
            number += 1;
        }
        candidate
    }
}

/// Make a relative path that cannot lead out of its directory, from names
/// separated by `/`.
pub fn sanitize(path: &str) -> PathBuf {
    path.split('/')
        .map(|name| {
            let name: String = name
                .chars()
                .map(|c| match c {
                    '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
                    c if c.is_control() => '_',
                    c => c,
                })
                .collect();
            // This covers "." and "..", and Windows drops dots at the end.
            let trimmed = name.trim_end_matches(['.', ' ']);
            if trimmed.len() == name.len() && !name.is_empty() {
                name
            } else {
                format!("{trimmed}_")
            }
        })
        .collect()
}

/// Write a relative path in the way that disks do, on any system.
pub fn with_slashes(path: &Path) -> String {
    let names: Vec<_> = path.iter().map(|name| name.to_string_lossy()).collect();
    names.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_inside_the_directory() {
        let cases = [
            ("../../etc/passwd", "_/_/etc/passwd"),
            ("/etc/passwd", "_/etc/passwd"),
            ("C:\\x", "C__x"),
            ("a/./b", "a/_/b"),
            ("", "_"),
            ("x\u{1b}[2J", "x_[2J"),
            (".info", ".info"),
        ];
        for (name, expected) in cases {
            assert_eq!(sanitize(name), PathBuf::from(expected), "{name:?}");
        }
    }

    #[test]
    fn keeps_names_that_differ_only_in_case() {
        let mut paths = PathAllocator::new();
        assert_eq!(paths.allocate("d/DISK2.RAW"), PathBuf::from("d/DISK2.RAW"));
        assert_eq!(
            paths.allocate("d/disk2.raw"),
            PathBuf::from("d/disk2~2.raw")
        );
        assert_eq!(
            paths.allocate("d/Disk2.raw"),
            PathBuf::from("d/Disk2~3.raw")
        );
        assert_eq!(paths.allocate("disk2.raw"), PathBuf::from("disk2.raw"));
    }
}
