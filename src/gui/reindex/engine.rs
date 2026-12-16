//! Detectarea si rularea motoarelor GIS care pot reconstrui indexul spatial
//! al unui File Geodatabase (.gdb).
//!
//! Ordinea de preferinta in modul "Automat":
//!   1. ArcGIS Pro      (arcpy, Python 3)
//!   2. ArcGIS Desktop  (arcpy, Python 2.7)
//!   3. QGIS            (GDAL/ogrinfo inclus in QGIS / OSGeo4W, GDAL >= 3.6)
//!   4. GDAL instalat   (ogrinfo din PATH, GDAL >= 3.6)
//!   5. GDAL descarcat de pe internet (micromamba + conda-forge)
//! (Preluat din proiectul RefacereIndexSpatial, același autor, licență MIT.)

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::util::{app_data_dir, hide_window};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineKind {
    ArcGisPro,
    ArcGisDesktop,
    Qgis,
    Gdal,
    GdalDownload,
}

#[derive(Clone, Debug)]
pub struct Engine {
    pub kind: EngineKind,
    /// Afisat in interfata.
    pub label: String,
    /// python.exe / propy.bat (ArcGIS) sau ogrinfo.exe (QGIS/GDAL).
    pub exe: PathBuf,
    /// Foldere adaugate la inceputul PATH-ului cand rulam executabilul.
    pub extra_path: Vec<PathBuf>,
    /// Variabile de mediu suplimentare (GDAL_DATA, PROJ_LIB ...).
    pub env: Vec<(String, String)>,
}

impl Engine {
    pub fn short_name(&self) -> &'static str {
        match self.kind {
            EngineKind::ArcGisPro => "ArcGIS Pro",
            EngineKind::ArcGisDesktop => "ArcGIS Desktop",
            EngineKind::Qgis => "QGIS",
            EngineKind::Gdal => "GDAL",
            EngineKind::GdalDownload => "GDAL (descarcat)",
        }
    }
}

/// Scriptul arcpy folosit atat cu ArcGIS Pro (Py3) cat si cu ArcGIS Desktop (Py2.7).
/// Coduri de iesire: 0 = tot OK, 1 = cel putin o clasa a esuat, 3 = arcpy indisponibil / licenta.
pub const ARCPY_SCRIPT: &str = r#"# -*- coding: utf-8 -*-
from __future__ import print_function
import sys, os
try:
    import arcpy
except Exception as e:
    print("FATAL|import arcpy a esuat: %s" % e)
    sys.stdout.flush()
    sys.exit(3)

gdb = sys.argv[1]
arcpy.env.workspace = gdb
arcpy.env.overwriteOutput = True
fcs = []
try:
    for fc in (arcpy.ListFeatureClasses() or []):
        fcs.append(fc)
    for ds in (arcpy.ListDatasets(feature_type="feature") or []):
        for fc in (arcpy.ListFeatureClasses(feature_dataset=ds) or []):
            fcs.append(ds + "/" + fc)
except Exception as e:
    print("FATAL|nu pot lista clasele: %s" % e)
    sys.exit(3)

print("COUNT|%d" % len(fcs))
sys.stdout.flush()
errors = 0
for fc in fcs:
    path = os.path.join(gdb, fc)
    try:
        try:
            arcpy.management.RemoveSpatialIndex(path)
        except Exception:
            pass
        arcpy.management.AddSpatialIndex(path)
        print("OK|%s" % fc)
    except Exception as e:
        errors += 1
        print("ERR|%s|%s" % (fc, str(e).replace("\n", " ")))
    sys.stdout.flush()
sys.exit(1 if errors else 0)
"#;

/// Gaseste toate motoarele instalate (fara cel descarcabil).
pub fn detect_engines() -> Vec<Engine> {
    let mut out = Vec::new();
    if let Some(e) = detect_arcgis_pro() {
        out.push(e);
    }
    out.extend(detect_arcgis_desktop());
    out.extend(detect_qgis());
    if let Some(e) = detect_gdal_path() {
        out.push(e);
    }
    if let Some(e) = existing_downloaded_gdal() {
        out.push(e);
    }
    out
}

fn program_files() -> Vec<PathBuf> {
    let mut v = Vec::new();
    for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
        if let Ok(p) = std::env::var(var) {
            let p = PathBuf::from(p);
            if !v.contains(&p) {
                v.push(p);
            }
        }
    }
    if v.is_empty() {
        v.push(PathBuf::from(r"C:\Program Files"));
        v.push(PathBuf::from(r"C:\Program Files (x86)"));
    }
    v
}

#[cfg(windows)]
fn reg_install_dir(key: &str) -> Option<PathBuf> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        if let Ok(k) = RegKey::predef(root).open_subkey(key) {
            if let Ok(s) = k.get_value::<String, _>("InstallDir") {
                return Some(PathBuf::from(s));
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn reg_install_dir(_key: &str) -> Option<PathBuf> {
    None
}

fn detect_arcgis_pro() -> Option<Engine> {
    let mut roots = Vec::new();
    if let Some(d) = reg_install_dir(r"SOFTWARE\ESRI\ArcGISPro") {
        roots.push(d);
    }
    for pf in program_files() {
        roots.push(pf.join("ArcGIS").join("Pro"));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        roots.push(PathBuf::from(local).join("Programs").join("ArcGIS").join("Pro"));
    }
    for r in roots {
        let propy = r.join(r"bin\Python\Scripts\propy.bat");
        let py = r.join(r"bin\Python\envs\arcgispro-py3\python.exe");
        let exe = if propy.exists() {
            propy
        } else if py.exists() {
            py
        } else {
            continue;
        };
        return Some(Engine {
            kind: EngineKind::ArcGisPro,
            label: format!("ArcGIS Pro ({})", r.display()),
            exe,
            extra_path: vec![r.join("bin")],
            env: vec![],
        });
    }
    None
}

fn detect_arcgis_desktop() -> Vec<Engine> {
    // Python-ul ArcMap: C:\Python27\ArcGIS10.x\python.exe (32 biti) sau
    // C:\Python27\ArcGISx6410.x\python.exe (Background Geoprocessing 64 biti).
    let mut found: Vec<(PathBuf, String)> = Vec::new();
    let mut bases = vec![PathBuf::from(r"C:\Python27")];
    if let Ok(sd) = std::env::var("SystemDrive") {
        let b = PathBuf::from(format!(r"{}\Python27", sd));
        if !bases.contains(&b) {
            bases.push(b);
        }
    }
    for base in bases {
        if let Ok(rd) = std::fs::read_dir(&base) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.to_lowercase().starts_with("arcgis") {
                    let py = e.path().join("python.exe");
                    if py.exists() {
                        found.push((py, name));
                    }
                }
            }
        }
    }
    // preferam 64 biti si versiunea cea mai noua
    found.sort_by(|a, b| {
        let a64 = a.1.to_lowercase().contains("x64");
        let b64 = b.1.to_lowercase().contains("x64");
        b64.cmp(&a64).then(b.1.cmp(&a.1))
    });
    found
        .into_iter()
        .take(1)
        .map(|(py, name)| Engine {
            kind: EngineKind::ArcGisDesktop,
            label: format!("ArcGIS Desktop ({})", name),
            exe: py,
            extra_path: vec![],
            env: vec![],
        })
        .collect()
}

fn gdal_env_for_root(root: &Path) -> (Vec<PathBuf>, Vec<(String, String)>) {
    let mut extra = vec![root.join("bin")];
    let mut env = Vec::new();
    for cand in [
        root.join(r"apps\gdal\share\gdal"),
        root.join(r"share\gdal"),
        root.join(r"apps\gdal-dev\share\gdal"),
    ] {
        if cand.exists() {
            env.push(("GDAL_DATA".into(), cand.display().to_string()));
            break;
        }
    }
    for cand in [root.join(r"share\proj"), root.join(r"apps\proj\share\proj")] {
        if cand.exists() {
            env.push(("PROJ_LIB".into(), cand.display().to_string()));
            env.push(("PROJ_DATA".into(), cand.display().to_string()));
            break;
        }
    }
    for cand in [root.join(r"apps\gdal\bin"), root.join(r"apps\Qt5\bin")] {
        if cand.exists() {
            extra.push(cand);
        }
    }
    (extra, env)
}

fn detect_qgis() -> Vec<Engine> {
    let mut roots: Vec<PathBuf> = Vec::new();
    for pf in program_files() {
        if let Ok(rd) = std::fs::read_dir(&pf) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_lowercase();
                if n.starts_with("qgis") {
                    roots.push(e.path());
                }
            }
        }
    }
    for p in [r"C:\OSGeo4W", r"C:\OSGeo4W64"] {
        roots.push(PathBuf::from(p));
    }
    roots.sort();
    roots.reverse(); // versiunea cea mai noua primul
    let mut out = Vec::new();
    for r in roots {
        let ogr = r.join(r"bin\ogrinfo.exe");
        if !ogr.exists() {
            continue;
        }
        let (extra_path, env) = gdal_env_for_root(&r);
        let mut e = Engine {
            kind: EngineKind::Qgis,
            label: String::new(),
            exe: ogr,
            extra_path,
            env,
        };
        match gdal_version(&e) {
            Some(v) if v >= (3, 6) => {
                e.label = format!("QGIS ({}, GDAL {}.{})", r.display(), v.0, v.1);
                out.push(e);
                break;
            }
            _ => continue,
        }
    }
    out
}

fn detect_gdal_path() -> Option<Engine> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let exe = dir.join(if cfg!(windows) { "ogrinfo.exe" } else { "ogrinfo" });
        if exe.exists() {
            let e = Engine {
                kind: EngineKind::Gdal,
                label: String::new(),
                exe: exe.clone(),
                extra_path: vec![],
                env: vec![],
            };
            if let Some(v) = gdal_version(&e) {
                if v >= (3, 6) {
                    return Some(Engine {
                        label: format!("GDAL {}.{} ({})", v.0, v.1, dir.display()),
                        ..e
                    });
                }
            }
        }
    }
    None
}

fn downloaded_env_dir() -> PathBuf {
    app_data_dir().join("gdal_env")
}

fn downloaded_ogrinfo() -> PathBuf {
    downloaded_env_dir().join(r"Library\bin\ogrinfo.exe")
}

fn downloaded_engine() -> Engine {
    let root = downloaded_env_dir();
    let lib = root.join("Library");
    let mut env = Vec::new();
    let gd = lib.join(r"share\gdal");
    env.push(("GDAL_DATA".into(), gd.display().to_string()));
    let pj = lib.join(r"share\proj");
    env.push(("PROJ_LIB".into(), pj.display().to_string()));
    env.push(("PROJ_DATA".into(), pj.display().to_string()));
    Engine {
        kind: EngineKind::GdalDownload,
        label: format!("GDAL descarcat ({})", root.display()),
        exe: downloaded_ogrinfo(),
        extra_path: vec![lib.join("bin"), root.clone(), root.join("Scripts")],
        env,
    }
}

fn existing_downloaded_gdal() -> Option<Engine> {
    if downloaded_ogrinfo().exists() {
        let e = downloaded_engine();
        if gdal_version(&e).map(|v| v >= (3, 6)).unwrap_or(false) {
            return Some(e);
        }
    }
    None
}

/// Descarca GDAL de pe internet: micromamba (un singur exe, GitHub) +
/// pachetul `gdal` din conda-forge, intr-un folder al aplicatiei.
pub fn download_gdal(log: &dyn Fn(String)) -> Result<Engine, String> {
    if let Some(e) = existing_downloaded_gdal() {
        return Ok(e);
    }
    let base = app_data_dir();
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let mm = base.join("micromamba.exe");
    if !mm.exists() {
        let url = "https://github.com/mamba-org/micromamba-releases/releases/latest/download/micromamba-win-64";
        log(format!("Descarc micromamba de la {url} ..."));
        download_file(url, &mm)?;
    }
    log("Instalez GDAL din conda-forge (poate dura cateva minute) ...".into());
    let env_dir = downloaded_env_dir();
    let mut cmd = Command::new(&mm);
    cmd.arg("create")
        .arg("-y")
        .arg("-r")
        .arg(base.join("mamba_root"))
        .arg("-p")
        .arg(&env_dir)
        .arg("-c")
        .arg("conda-forge")
        .arg("gdal>=3.6")
        .stdin(Stdio::null());
    hide_window(&mut cmd);
    let out = cmd.output().map_err(|e| format!("micromamba nu a pornit: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "instalarea GDAL a esuat: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let e = downloaded_engine();
    match gdal_version(&e) {
        Some(v) if v >= (3, 6) => {
            log(format!("GDAL {}.{} instalat in {}", v.0, v.1, env_dir.display()));
            Ok(e)
        }
        _ => Err("GDAL a fost descarcat dar ogrinfo nu ruleaza".into()),
    }
}

fn download_file(url: &str, dest: &Path) -> Result<(), String> {
    let tmp = dest.with_extension("part");
    // 1) curl.exe (inclus in Windows 10/11)
    let mut c = Command::new("curl.exe");
    c.args(["-L", "--fail", "-s", "-o"]).arg(&tmp).arg(url);
    hide_window(&mut c);
    let ok = c.status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        // 2) PowerShell (respecta proxy-ul sistemului)
        let ps = format!(
            "[Net.ServicePointManager]::SecurityProtocol='Tls12'; Invoke-WebRequest -UseBasicParsing -Uri '{}' -OutFile '{}'",
            url,
            tmp.display().to_string().replace('\'', "''")
        );
        let mut c = Command::new("powershell.exe");
        c.args(["-NoProfile", "-NonInteractive", "-Command", &ps]);
        hide_window(&mut c);
        let ok = c.status().map(|s| s.success()).unwrap_or(false);
        if !ok {
            return Err(format!("descarcarea a esuat: {url}"));
        }
    }
    std::fs::rename(&tmp, dest).map_err(|e| e.to_string())
}

pub fn command_for(engine: &Engine) -> Command {
    let mut cmd = Command::new(&engine.exe);
    if !engine.extra_path.is_empty() {
        let mut paths: Vec<PathBuf> = engine.extra_path.clone();
        if let Some(p) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&p));
        }
        if let Ok(joined) = std::env::join_paths(paths) {
            cmd.env("PATH", joined);
        }
    }
    for (k, v) in &engine.env {
        cmd.env(k, v);
    }
    cmd.env("PYTHONIOENCODING", "utf-8");
    cmd.stdin(Stdio::null());
    hide_window(&mut cmd);
    cmd
}

/// "GDAL 3.9.1, released 2024/06/22" -> (3, 9)
pub fn gdal_version(engine: &Engine) -> Option<(u32, u32)> {
    let out = command_for(engine).arg("--version").output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    let v = s.trim().strip_prefix("GDAL ")?;
    let mut it = v.split(|c: char| c == '.' || c == ',' || c == ' ');
    let major = it.next()?.parse().ok()?;
    let minor = it.next()?.parse().ok()?;
    Some((major, minor))
}

/// Rezultatul reindexarii unui .gdb.
pub struct GdbResult {
    pub ok: Vec<String>,
    pub failed: Vec<(String, String)>,
}

/// Eroare de mediu (motorul nu poate rula deloc) -> se incearca urmatorul motor.
pub enum RunError {
    EngineUnavailable(String),
    Failed(String),
}

pub fn rebuild_gdb(engine: &Engine, gdb: &Path, log: &dyn Fn(String)) -> Result<GdbResult, RunError> {
    match engine.kind {
        EngineKind::ArcGisPro | EngineKind::ArcGisDesktop => rebuild_arcpy(engine, gdb, log),
        _ => rebuild_gdal(engine, gdb, log),
    }
}

fn rebuild_arcpy(engine: &Engine, gdb: &Path, log: &dyn Fn(String)) -> Result<GdbResult, RunError> {
    let script = app_data_dir().join("rebuild_spatial_index.py");
    let _ = std::fs::create_dir_all(app_data_dir());
    std::fs::write(&script, ARCPY_SCRIPT).map_err(|e| RunError::Failed(e.to_string()))?;
    let is_bat = engine
        .exe
        .extension()
        .map(|e| e.eq_ignore_ascii_case("bat"))
        .unwrap_or(false);
    let mut cmd = if is_bat {
        // propy.bat trebuie rulat prin cmd.exe
        let mut c = Command::new("cmd.exe");
        c.arg("/C").arg(&engine.exe);
        hide_window(&mut c);
        c.stdin(Stdio::null());
        c.env("PYTHONIOENCODING", "utf-8");
        c
    } else {
        command_for(engine)
    };
    cmd.arg(&script).arg(gdb);
    let out = cmd
        .output()
        .map_err(|e| RunError::EngineUnavailable(format!("nu pot porni {}: {e}", engine.exe.display())))?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let mut res = GdbResult { ok: vec![], failed: vec![] };
    let mut fatal = None;
    for line in stdout.lines() {
        let mut parts = line.trim().splitn(3, '|');
        match (parts.next(), parts.next(), parts.next()) {
            (Some("OK"), Some(fc), _) => {
                log(format!("    [OK] {fc}"));
                res.ok.push(fc.to_string());
            }
            (Some("ERR"), Some(fc), msg) => {
                let m = msg.unwrap_or("").to_string();
                log(format!("    [EROARE] {fc}: {m}"));
                res.failed.push((fc.to_string(), m));
            }
            (Some("COUNT"), Some(n), _) => log(format!("    {n} clase de obiecte gasite")),
            (Some("FATAL"), Some(m), _) => fatal = Some(m.to_string()),
            _ => {}
        }
    }
    match out.status.code() {
        Some(3) => Err(RunError::EngineUnavailable(fatal.unwrap_or(stderr))),
        Some(0) | Some(1) => Ok(res),
        _ => {
            let msg = fatal.unwrap_or_else(|| {
                let t = stderr.trim();
                if t.is_empty() { stdout.trim().to_string() } else { t.to_string() }
            });
            if res.ok.is_empty() && res.failed.is_empty() {
                Err(RunError::EngineUnavailable(msg))
            } else {
                Err(RunError::Failed(msg))
            }
        }
    }
}

/// Lista straturilor cu geometrie dintr-un .gdb (via ogrinfo).
pub fn gdal_list_spatial_layers(engine: &Engine, gdb: &Path) -> Result<Vec<String>, String> {
    let out = command_for(engine)
        .args(["-ro", "-q"])
        .arg(gdb)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let s = String::from_utf8_lossy(&out.stdout);
    let mut layers = Vec::new();
    for line in s.lines() {
        // "1: nume_strat (Multi Polygon)"  sau  "2: tabel (None)" / "2: tabel"
        // GDAL >= 3.8 cu -q: "Layer: nume_strat (Multi Polygon)"
        let line = line.trim();
        let Some((num, rest)) = line.split_once(": ") else { continue };
        if num.parse::<u32>().is_err() && num != "Layer" {
            continue;
        }
        if let Some(idx) = rest.find(" (") {
            let name = &rest[..idx];
            let geom = rest[idx + 2..].trim_end_matches(')');
            if !geom.eq_ignore_ascii_case("none") {
                layers.push(name.to_string());
            }
        }
    }
    Ok(layers)
}

fn rebuild_gdal(engine: &Engine, gdb: &Path, log: &dyn Fn(String)) -> Result<GdbResult, RunError> {
    let layers = gdal_list_spatial_layers(engine, gdb).map_err(RunError::EngineUnavailable)?;
    log(format!("    {} clase de obiecte gasite", layers.len()));
    let mut res = GdbResult { ok: vec![], failed: vec![] };
    for l in layers {
        let mut err = None;
        for sql in [format!("RECOMPUTE EXTENT ON {l}"), format!("CREATE SPATIAL INDEX ON {l}")] {
            let out = command_for(engine)
                .args(["-update", "-q"])
                .arg(gdb)
                .arg("-sql")
                .arg(&sql)
                .output();
            match out {
                Ok(o) => {
                    let se = String::from_utf8_lossy(&o.stderr);
                    // GDAL (3.6 - 3.12) raporteaza gresit "Invalid layer name" dupa
                    // ce CREATE SPATIAL INDEX a reusit (lipseste un `return` in
                    // driver). Stratul exista (l-am listat), deci ignoram mesajul.
                    let is_spx = sql.starts_with("CREATE SPATIAL INDEX");
                    let bad: Vec<&str> = se
                        .lines()
                        .filter(|x| x.contains("ERROR"))
                        .filter(|x| !(is_spx && x.contains("Invalid layer name")))
                        .collect();
                    if (!o.status.success() && !is_spx) || !bad.is_empty() {
                        err = Some(format!("{sql}: {}", bad.join(" ")));
                        break;
                    }
                }
                Err(e) => {
                    err = Some(e.to_string());
                    break;
                }
            }
        }
        match err {
            None => {
                log(format!("    [OK] {l}"));
                res.ok.push(l);
            }
            Some(m) => {
                log(format!("    [EROARE] {l}: {m}"));
                res.failed.push((l, m));
            }
        }
    }
    // verificare: fiecare clasa cu geometrie are un fisier .spx
    let spx = std::fs::read_dir(gdb)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_name().to_string_lossy().to_lowercase().ends_with(".spx"))
                .count()
        })
        .unwrap_or(0);
    log(format!("    Verificare: {spx} fisiere de index spatial (.spx) in gdb"));
    if spx < res.ok.len() {
        return Err(RunError::Failed(format!(
            "dupa reindexare exista doar {spx} fisiere .spx pentru {} clase",
            res.ok.len()
        )));
    }
    Ok(res)
}
