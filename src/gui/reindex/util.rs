//! Funcții ajutătoare: dosarul de lucru, dimensiuni, copiere, căutarea .gdb-urilor.
//! (Preluat din proiectul RefacereIndexSpatial, același autor, licență MIT.)
use std::path::{Path, PathBuf};
use std::process::Command;

/// Folderul de lucru al aplicatiei (%LOCALAPPDATA%\RefacereIndexSpatial).
pub fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("RefacereIndexSpatial")
}

/// Ascunde fereastra de consola a proceselor copil (Windows).
#[cfg(windows)]
pub fn hide_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub fn hide_window(_cmd: &mut Command) {}

pub fn dir_size(p: &Path) -> u64 {
    if p.is_file() {
        return p.metadata().map(|m| m.len()).unwrap_or(0);
    }
    let mut total = 0;
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            total += dir_size(&e.path());
        }
    }
    total
}

pub fn human_size(b: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{b} B") } else { format!("{v:.1} {}", units[i]) }
}

pub fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let p = e.path();
        let t = dst.join(e.file_name());
        if p.is_dir() {
            copy_dir(&p, &t)?;
        } else {
            std::fs::copy(&p, &t)?;
        }
    }
    Ok(())
}

pub fn is_gdb_dir(p: &Path) -> bool {
    p.is_dir()
        && p.extension().map(|e| e.eq_ignore_ascii_case("gdb")).unwrap_or(false)
}

/// Toate folderele .gdb dintr-un arbore (nu coboara in interiorul unui .gdb).
pub fn find_gdbs(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if is_gdb_dir(root) {
        out.push(root.to_path_buf());
        return out;
    }
    if let Ok(rd) = std::fs::read_dir(root) {
        let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                out.extend(find_gdbs(&p));
            }
        }
    }
    out
}

/// Fisierele .lock ale ArcGIS dintr-un .gdb (indica faptul ca e deschis).
pub fn gdb_locks(gdb: &Path) -> Vec<String> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(gdb) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.to_lowercase().ends_with(".lock") {
                v.push(n);
            }
        }
    }
    v
}
