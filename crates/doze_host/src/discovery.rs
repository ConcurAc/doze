//! Directory scanning for plugin libraries.
//!
//! [`scan`] walks `root` recursively, loads every entry whose name ends with
//! [`HostApi::SUFFIX`] (a `.clap`/`.vst3` file or bundle directory), and asks
//! the backend for its descriptors. Entries that fail to load are skipped: a
//! broken plugin should not abort discovery.

use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{HostApi, descriptor::PluginDescriptor};

/// Resolve `path` to the shared library that can actually be opened.
///
/// A plain file is returned unchanged. A bundle directory (macOS-style
/// `Foo.vst3/Contents/MacOS/Foo`, Windows `Foo.vst3/Contents/x86_64-win/Foo.vst3`)
/// is searched for its inner binary: a file named like the bundle beats a file
/// with a library extension, which beats anything else.
pub fn resolve_binary(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    let stem = path.file_stem()?;
    let mut best: Option<(u8, PathBuf)> = None;
    let mut files = Vec::new();
    collect_files(path, &mut files);
    for file in files {
        let score = if file.file_stem() == Some(stem) {
            2
        } else if matches!(
            file.extension().and_then(|ext| ext.to_str()),
            Some("so" | "dylib" | "dll" | "vst3")
        ) {
            1
        } else {
            0
        };
        if best.as_ref().is_none_or(|(best_score, _)| score > *best_score) {
            best = Some((score, file));
        }
    }
    best.map(|(_, file)| file)
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(file_type) if file_type.is_dir() => collect_files(&path, out),
            Ok(_) => out.push(path),
            Err(_) => {}
        }
    }
}

/// Find every loadable plugin under `root`.
///
/// Returns `(library path, descriptor)` pairs sorted by name. The library is
/// opened and closed during the scan; instances are not created.
pub fn scan<A: HostApi>(root: &Path) -> Vec<(PathBuf, PluginDescriptor)> {
    let mut found = Vec::new();
    walk::<A>(root, &mut found);
    found.sort_by(|a, b| a.1.name.cmp(&b.1.name));
    found
}

fn walk<A: HostApi>(dir: &Path, out: &mut Vec<(PathBuf, PluginDescriptor)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let matches = path.extension().is_some_and(|ext| ext == A::SUFFIX);
        if file_type.is_dir() && !matches {
            walk::<A>(&path, out);
        } else if matches {
            out.extend(describe::<A>(&path));
        }
    }
}

fn describe<A: HostApi>(path: &Path) -> Vec<(PathBuf, PluginDescriptor)> {
    let Ok(library) = A::load(path) else {
        return Vec::new();
    };
    A::descriptors(&library)
        .into_iter()
        .map(|descriptor| (path.to_path_buf(), descriptor))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("doze-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn plain_file_passes_through() {
        let dir = temp_dir("resolve-file");
        let file = dir.join("plain.so");
        std::fs::write(&file, b"").unwrap();
        assert_eq!(resolve_binary(&file).as_deref(), Some(file.as_path()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn bundle_resolves_to_stem_named_binary() {
        let dir = temp_dir("resolve-bundle");
        let bundle = dir.join("Foo.vst3");
        let binary = bundle.join("Contents/x86_64-linux/Foo.so");
        std::fs::create_dir_all(binary.parent().unwrap()).unwrap();
        let doc = bundle.join("Contents/Resources/doc.pdf");
        std::fs::create_dir_all(doc.parent().unwrap()).unwrap();
        std::fs::write(doc, b"").unwrap();
        std::fs::write(&binary, b"").unwrap();

        assert_eq!(resolve_binary(&bundle).as_deref(), Some(binary.as_path()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_bundle_is_none() {
        let dir = temp_dir("resolve-empty");
        assert_eq!(resolve_binary(&dir), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
