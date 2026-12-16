//! Procesarea surselor intr-un fir separat: copie de lucru, reindexare,
//! apoi suprascrierea originalului in acelasi format (.gdb / .zip).
//! (Preluat din proiectul RefacereIndexSpatial, același autor, licență MIT.)

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::Instant;

use super::engine::{self, Engine, EngineKind, GdbResult, RunError};
use super::scan::{Source, SourceKind, Status};
use super::util::{app_data_dir, copy_dir, find_gdbs, gdb_locks};

pub enum Msg {
    Log(String),
    Item { idx: usize, status: Status, engine: String, message: String },
    Done { report: String, report_path: Option<PathBuf> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineChoice {
    Auto,
    Specific(usize),
    Download,
}

struct Ctx<'a> {
    tx: &'a Sender<Msg>,
    /// Motoarele in ordinea in care se incearca.
    engines: Vec<Engine>,
    allow_download: bool,
}

impl Ctx<'_> {
    fn log(&self, s: String) {
        let _ = self.tx.send(Msg::Log(s));
    }
}

pub fn run(sources: Vec<(usize, Source)>, detected: Vec<Engine>, choice: EngineChoice, tx: Sender<Msg>) {
    let started = chrono::Local::now();
    let (engines, allow_download) = match &choice {
        EngineChoice::Auto => (detected.clone(), true),
        EngineChoice::Specific(i) => (detected.get(*i).cloned().into_iter().collect(), false),
        EngineChoice::Download => (vec![], true),
    };
    let mut ctx = Ctx { tx: &tx, engines, allow_download };
    if ctx.engines.is_empty() && ctx.allow_download {
        ctx.log("Niciun motor GIS local - descarc GDAL de pe internet ...".into());
        ensure_download(&mut ctx);
    }

    let mut lines = Vec::new();
    lines.push("RAPORT REFACERE INDEX SPATIAL".to_string());
    lines.push(format!("Data: {}", started.format("%Y-%m-%d %H:%M:%S")));
    lines.push(format!(
        "Motoare disponibile: {}",
        if ctx.engines.is_empty() {
            "niciunul".to_string()
        } else {
            ctx.engines.iter().map(|e| e.label.clone()).collect::<Vec<_>>().join("; ")
        }
    ));
    lines.push(String::new());

    let (mut n_ok, mut n_fail) = (0, 0);
    for (idx, src) in sources {
        let t0 = Instant::now();
        let _ = tx.send(Msg::Item { idx, status: Status::Running, engine: String::new(), message: "in lucru...".into() });
        ctx.log(format!("=== {} ===", src.path.display()));
        let r = match src.kind {
            SourceKind::Gdb => process_gdb_source(&mut ctx, &src.path),
            SourceKind::Zip => process_zip_source(&mut ctx, &src.path),
        };
        let secs = t0.elapsed().as_secs_f32();
        match r {
            Ok((engine, n)) => {
                n_ok += 1;
                let m = format!("{n} clase reindexate, original suprascris ({secs:.1}s)");
                ctx.log(format!("SUCCES: {} - {m} - motor: {engine}", src.path.display()));
                lines.push(format!("[SUCCES] {}\n    Motor folosit: {engine}\n    {m}", src.path.display()));
                let _ = tx.send(Msg::Item { idx, status: Status::Ok, engine, message: m });
            }
            Err((engine, m)) => {
                n_fail += 1;
                ctx.log(format!("ESUAT: {} - {m}", src.path.display()));
                lines.push(format!(
                    "[ESUAT]  {}\n    Motor folosit: {}\n    {m}\n    Originalul NU a fost modificat.",
                    src.path.display(),
                    if engine.is_empty() { "-".to_string() } else { engine.clone() }
                ));
                let _ = tx.send(Msg::Item { idx, status: Status::Failed, engine, message: m });
            }
        }
    }
    lines.push(String::new());
    lines.push(format!("Total: {} reusite, {} esuate", n_ok, n_fail));
    let report = lines.join("\n");
    let report_path = save_report(&report, &started);
    if let Some(p) = &report_path {
        ctx.log(format!("Raport salvat: {}", p.display()));
    }
    let _ = tx.send(Msg::Done { report, report_path });
}

fn save_report(report: &str, t: &chrono::DateTime<chrono::Local>) -> Option<PathBuf> {
    let name = format!("raport_{}.txt", t.format("%Y%m%d_%H%M%S"));
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            dirs.push(d.join("Rapoarte"));
        }
    }
    dirs.push(app_data_dir().join("Rapoarte"));
    for d in dirs {
        if std::fs::create_dir_all(&d).is_ok() {
            let p = d.join(&name);
            // BOM UTF-8 ca Notepad sa afiseze corect diacriticele
            let mut data = vec![0xEF, 0xBB, 0xBF];
            data.extend_from_slice(report.replace('\n', "\r\n").as_bytes());
            if std::fs::write(&p, data).is_ok() {
                return Some(p);
            }
        }
    }
    None
}

fn ensure_download(ctx: &mut Ctx) -> bool {
    if ctx.engines.iter().any(|e| e.kind == EngineKind::GdalDownload) {
        return true;
    }
    let tx = ctx.tx.clone();
    match engine::download_gdal(&move |s| {
        let _ = tx.send(Msg::Log(s));
    }) {
        Ok(e) => {
            ctx.engines.push(e);
            true
        }
        Err(e) => {
            ctx.log(format!("Descarcarea GDAL a esuat: {e}"));
            ctx.allow_download = false;
            false
        }
    }
}

/// Reindexeaza un .gdb incercand motoarele pe rand; un motor care nu poate
/// rula (lipsa licenta, arcpy stricat ...) e eliminat si se trece la urmatorul.
fn rebuild_with_fallback(ctx: &mut Ctx, gdb: &Path) -> Result<(String, GdbResult), (String, String)> {
    loop {
        if ctx.engines.is_empty() {
            if ctx.allow_download && ensure_download(ctx) {
                continue;
            }
            return Err((String::new(), "niciun motor GIS disponibil (ArcGIS Pro/Desktop, QGIS sau GDAL)".into()));
        }
        let eng = ctx.engines[0].clone();
        ctx.log(format!("  Motor: {} -> {}", eng.label, gdb.display()));
        let tx = ctx.tx.clone();
        let logf = move |s: String| {
            let _ = tx.send(Msg::Log(s));
        };
        match engine::rebuild_gdb(&eng, gdb, &logf) {
            Ok(r) => return Ok((eng.short_name().to_string(), r)),
            Err(RunError::EngineUnavailable(m)) => {
                ctx.log(format!("  {} indisponibil: {m}. Incerc urmatorul motor.", eng.short_name()));
                ctx.engines.remove(0);
            }
            Err(RunError::Failed(m)) => return Err((eng.short_name().to_string(), m)),
        }
    }
}

fn check_result(engine: &str, r: &GdbResult) -> Result<usize, (String, String)> {
    if r.ok.is_empty() && r.failed.is_empty() {
        return Err((engine.to_string(), "nu s-a gasit nicio clasa de obiecte cu geometrie".into()));
    }
    if !r.failed.is_empty() {
        let names: Vec<String> = r.failed.iter().map(|(n, m)| format!("{n} ({m})")).collect();
        return Err((engine.to_string(), format!("esuat pentru: {}", names.join("; "))));
    }
    Ok(r.ok.len())
}

fn sibling(p: &Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_os_string();
    s.push(suffix);
    PathBuf::from(s)
}

fn copy_dir_no_locks(src: &Path, dst: &Path) -> std::io::Result<()> {
    copy_dir(src, dst)?;
    for l in gdb_locks(dst) {
        let _ = std::fs::remove_file(dst.join(l));
    }
    Ok(())
}

/// .gdb: copie de lucru langa original -> reindexare -> inlocuire.
fn process_gdb_source(ctx: &mut Ctx, gdb: &Path) -> Result<(String, usize), (String, String)> {
    let locks = gdb_locks(gdb);
    if !locks.is_empty() {
        ctx.log(format!(
            "  Atentie: {} fisiere .lock (gdb-ul poate fi deschis in ArcGIS/QGIS).",
            locks.len()
        ));
    }
    let work = sibling(gdb, ".__lucru.gdb");
    let _ = std::fs::remove_dir_all(&work);
    copy_dir_no_locks(gdb, &work).map_err(|e| (String::new(), format!("nu pot copia gdb-ul: {e}")))?;
    let res = rebuild_with_fallback(ctx, &work);
    let (engine, r) = match res {
        Ok(x) => x,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&work);
            return Err(e);
        }
    };
    let n = match check_result(&engine, &r) {
        Ok(n) => n,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&work);
            return Err(e);
        }
    };
    for l in gdb_locks(&work) {
        let _ = std::fs::remove_file(work.join(l));
    }
    // Inlocuire: original -> .__vechi, lucru -> original, sterge .__vechi
    let old = sibling(gdb, ".__vechi");
    let _ = std::fs::remove_dir_all(&old);
    if let Err(e) = std::fs::rename(gdb, &old) {
        let _ = std::fs::remove_dir_all(&work);
        return Err((engine, format!("nu pot inlocui originalul (este deschis in alt program?): {e}")));
    }
    if let Err(e) = std::fs::rename(&work, gdb) {
        let _ = std::fs::rename(&old, gdb);
        let _ = std::fs::remove_dir_all(&work);
        return Err((engine, format!("nu pot muta rezultatul peste original: {e}")));
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok((engine, n))
}

/// .zip: dezarhivare -> reindexare fiecare .gdb -> rearhivare peste original.
fn process_zip_source(ctx: &mut Ctx, zip_path: &Path) -> Result<(String, usize), (String, String)> {
    let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S%3f").to_string();
    let work = app_data_dir().join("lucru").join(stamp);
    let _ = std::fs::create_dir_all(&work);
    let cleanup = |w: &Path| {
        let _ = std::fs::remove_dir_all(w);
    };
    ctx.log("  Dezarhivez ...".into());
    if let Err(e) = extract_zip(zip_path, &work) {
        cleanup(&work);
        return Err((String::new(), format!("dezarhivarea a esuat: {e}")));
    }
    let gdbs = find_gdbs(&work);
    if gdbs.is_empty() {
        cleanup(&work);
        return Err((String::new(), "arhiva nu contine niciun .gdb".into()));
    }
    let mut engines_used: Vec<String> = Vec::new();
    let mut total = 0;
    for g in &gdbs {
        match rebuild_with_fallback(ctx, g) {
            Ok((engine, r)) => {
                if !engines_used.contains(&engine) {
                    engines_used.push(engine.clone());
                }
                match check_result(&engine, &r) {
                    Ok(n) => total += n,
                    Err(e) => {
                        cleanup(&work);
                        return Err(e);
                    }
                }
            }
            Err(e) => {
                cleanup(&work);
                return Err(e);
            }
        }
        for l in gdb_locks(g) {
            let _ = std::fs::remove_file(g.join(l));
        }
    }
    let engine = engines_used.join(", ");
    ctx.log("  Rearhivez ...".into());
    let new_zip = sibling(zip_path, ".__nou");
    if let Err(e) = write_zip(&work, &new_zip) {
        let _ = std::fs::remove_file(&new_zip);
        cleanup(&work);
        return Err((engine, format!("arhivarea a esuat: {e}")));
    }
    cleanup(&work);
    let old = sibling(zip_path, ".__vechi");
    let _ = std::fs::remove_file(&old);
    if let Err(e) = std::fs::rename(zip_path, &old) {
        let _ = std::fs::remove_file(&new_zip);
        return Err((engine, format!("nu pot inlocui arhiva originala (este deschisa?): {e}")));
    }
    if let Err(e) = std::fs::rename(&new_zip, zip_path) {
        let _ = std::fs::rename(&old, zip_path);
        return Err((engine, format!("nu pot muta arhiva noua peste original: {e}")));
    }
    let _ = std::fs::remove_file(&old);
    Ok((engine, total))
}

fn extract_zip(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let f = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut ar = zip::ZipArchive::new(std::io::BufReader::new(f)).map_err(|e| e.to_string())?;
    for i in 0..ar.len() {
        let mut file = ar.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = file.enclosed_name() else {
            return Err(format!("cale nesigura in arhiva: {}", String::from_utf8_lossy(file.name_raw())));
        };
        let out = dest.join(rel);
        if file.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let mut w = std::io::BufWriter::new(std::fs::File::create(&out).map_err(|e| e.to_string())?);
        std::io::copy(&mut file, &mut w).map_err(|e| e.to_string())?;
        w.flush().map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn write_zip(root: &Path, out: &Path) -> Result<(), String> {
    let f = std::fs::File::create(out).map_err(|e| e.to_string())?;
    let mut zw = zip::ZipWriter::new(std::io::BufWriter::new(f));
    let mut files = Vec::new();
    collect_files(root, root, &mut files);
    let mut buf = vec![0u8; 1 << 20];
    for (rel, p, is_dir) in files {
        if is_dir {
            zw.add_directory(format!("{rel}/"), zip::write::SimpleFileOptions::default())
                .map_err(|e| e.to_string())?;
            continue;
        }
        let size = p.metadata().map(|m| m.len()).unwrap_or(0);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(size >= 0xFFFF_FFFF)
            .last_modified_time(zip_time(&p));
        zw.start_file(rel, opts).map_err(|e| e.to_string())?;
        let mut r = std::fs::File::open(&p).map_err(|e| e.to_string())?;
        loop {
            let n = r.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            zw.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        }
    }
    let mut inner = zw.finish().map_err(|e| e.to_string())?;
    inner.flush().map_err(|e| e.to_string())?;
    Ok(())
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf, bool)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        let rel = p
            .strip_prefix(root)
            .unwrap_or(&p)
            .to_string_lossy()
            .replace('\\', "/");
        if p.is_dir() {
            let before = out.len();
            collect_files(root, &p, out);
            if out.len() == before {
                out.push((rel, p, true)); // folder gol
            }
        } else {
            if rel.to_lowercase().ends_with(".lock") {
                continue;
            }
            out.push((rel, p, false));
        }
    }
}

fn zip_time(p: &Path) -> zip::DateTime {
    use chrono::{Datelike, Timelike};
    let t: chrono::DateTime<chrono::Local> = p
        .metadata()
        .and_then(|m| m.modified())
        .map(chrono::DateTime::from)
        .unwrap_or_else(|_| chrono::Local::now());
    zip::DateTime::from_date_and_time(
        t.year().clamp(1980, 2107) as u16,
        t.month() as u8,
        t.day() as u8,
        t.hour() as u8,
        t.minute() as u8,
        t.second() as u8,
    )
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cadastru_reindex_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Arhivarea și dezarhivarea păstrează structura (inclusiv folderele goale) și
    /// lasă afară fișierele .lock; scanarea găsește .gdb-urile din arhivă.
    #[test]
    fn zip_roundtrip_and_scan() {
        let d = tmp("zip");
        let src = d.join("src");
        let gdb = src.join("livrare").join("test.gdb");
        std::fs::create_dir_all(&gdb).unwrap();
        std::fs::write(gdb.join("a00000001.gdbtable"), b"tabel").unwrap();
        std::fs::write(gdb.join("a00000009.spx"), b"index").unwrap();
        std::fs::write(gdb.join("x.sr.lock"), b"").unwrap();
        std::fs::create_dir_all(src.join("gol")).unwrap();
        let z = d.join("arhiva.zip");
        write_zip(&src, &z).unwrap();
        assert_eq!(super::super::scan::gdbs_in_zip(&z).unwrap(), vec!["livrare/test.gdb".to_string()]);
        let out = d.join("out");
        extract_zip(&z, &out).unwrap();
        let g = out.join("livrare").join("test.gdb");
        assert_eq!(std::fs::read(g.join("a00000001.gdbtable")).unwrap(), b"tabel");
        assert!(g.join("a00000009.spx").exists());
        assert!(!g.join("x.sr.lock").exists());
        assert!(out.join("gol").is_dir());
        // un folder obișnuit: se găsesc și .gdb-ul și arhiva care conține .gdb
        let mut log = Vec::new();
        let found = super::super::scan::scan_path(&d, &mut log);
        assert!(found.iter().any(|s| s.kind == super::super::scan::SourceKind::Zip));
        assert!(found.iter().any(|s| s.kind == super::super::scan::SourceKind::Gdb));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sizes_and_siblings() {
        assert_eq!(super::super::util::human_size(512), "512 B");
        assert_eq!(super::super::util::human_size(1536), "1.5 KB");
        assert_eq!(sibling(Path::new("/a/b.gdb"), ".__vechi"), PathBuf::from("/a/b.gdb.__vechi"));
    }
}
