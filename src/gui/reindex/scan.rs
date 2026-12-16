//! Gasirea surselor (.gdb si .zip care contin .gdb) dintr-o selectie.
//! (Preluat din proiectul RefacereIndexSpatial, același autor, licență MIT.)

use std::path::{Path, PathBuf};

use super::util::{dir_size, find_gdbs, is_gdb_dir};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    Gdb,
    Zip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Pending,
    Running,
    Ok,
    Failed,
}

#[derive(Clone, Debug)]
pub struct Source {
    pub kind: SourceKind,
    pub path: PathBuf,
    /// Numele .gdb-urilor (pentru .zip: caile din arhiva).
    pub gdbs: Vec<String>,
    pub size: u64,
    pub selected: bool,
    pub status: Status,
    pub engine_used: String,
    pub message: String,
}

impl Source {
    fn new(kind: SourceKind, path: PathBuf, gdbs: Vec<String>, size: u64) -> Self {
        Source {
            kind,
            path,
            gdbs,
            size,
            selected: true,
            status: Status::Pending,
            engine_used: String::new(),
            message: String::new(),
        }
    }
}

/// Numele .gdb-urilor dintr-o arhiva zip (doar citeste directorul central).
pub fn gdbs_in_zip(zip_path: &Path) -> Result<Vec<String>, String> {
    let f = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let archive = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    let mut set: Vec<String> = Vec::new();
    for name in archive.file_names() {
        let name = name.replace('\\', "/");
        let mut acc = String::new();
        for comp in name.split('/') {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(comp);
            if comp.to_lowercase().ends_with(".gdb") && name.len() > acc.len() {
                if !set.contains(&acc) {
                    set.push(acc.clone());
                }
                break;
            }
        }
    }
    set.sort();
    Ok(set)
}

fn is_zip(p: &Path) -> bool {
    p.is_file() && p.extension().map(|e| e.eq_ignore_ascii_case("zip")).unwrap_or(false)
}

/// Transforma o cale selectata (folder, .gdb sau .zip) in surse.
/// Pentru un folder obisnuit cauta recursiv .gdb-uri si .zip-uri cu .gdb.
pub fn scan_path(p: &Path, log: &mut Vec<String>) -> Vec<Source> {
    let mut out = Vec::new();
    if is_gdb_dir(p) {
        out.push(Source::new(
            SourceKind::Gdb,
            p.to_path_buf(),
            vec![p.file_name().unwrap_or_default().to_string_lossy().to_string()],
            dir_size(p),
        ));
    } else if is_zip(p) {
        match gdbs_in_zip(p) {
            Ok(g) if !g.is_empty() => {
                let size = p.metadata().map(|m| m.len()).unwrap_or(0);
                out.push(Source::new(SourceKind::Zip, p.to_path_buf(), g, size));
            }
            Ok(_) => log.push(format!("Ignorat (nu contine .gdb): {}", p.display())),
            Err(e) => log.push(format!("Arhiva nu poate fi citita {}: {e}", p.display())),
        }
    } else if p.is_dir() {
        for g in find_gdbs(p) {
            out.extend(scan_path(&g, log));
        }
        collect_zips(p, &mut out, log);
    }
    out
}

fn collect_zips(dir: &Path, out: &mut Vec<Source>, log: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if is_gdb_dir(&p) {
            continue;
        }
        if p.is_dir() {
            collect_zips(&p, out, log);
        } else if is_zip(&p) {
            out.extend(scan_path(&p, log));
        }
    }
}
