use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackKind {
    Cdda,
    File,
}

#[derive(Clone, Debug)]
pub struct Track {
    pub label: String,
    pub source: String,
    pub kind: TrackKind,
}

impl Track {
    pub fn is_cdda(&self) -> bool {
        self.kind == TrackKind::Cdda
    }
}

#[derive(Clone, Debug, Default)]
pub struct DiscState {
    pub present: bool,
    pub label: Option<String>,
    pub mountpoint: Option<String>,
    pub fstype: Option<String>,
}

pub fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub fn run(cmd: &str, args: &[&str]) -> String {
    match Command::new(cmd).args(args).output() {
        Ok(out) => {
            let mut text = String::from_utf8_lossy(&out.stdout).to_string();
            if !out.stderr.is_empty() {
                text.push('\n');
                text.push_str(&String::from_utf8_lossy(&out.stderr));
            }
            text
        }
        Err(e) => e.to_string(),
    }
}

pub fn run_ok(cmd: &str, args: &[&str]) -> bool {
    Command::new(cmd)
        .args(args)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn list_devices() -> Vec<String> {
    let mut devs = Vec::new();
    if let Ok(rd) = fs::read_dir("/dev") {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("sr") {
                let p = format!("/dev/{name}");
                if Path::new(&p).exists() {
                    devs.push(p);
                }
            }
        }
    }
    devs.sort();
    devs
}

pub fn cdda_uri(device: &str) -> String {
    let dev = device.trim_start_matches("/dev/");
    format!("cdda://{dev}/")
}

pub fn mount_cdda(device: &str) -> Result<(), String> {
    let uri = cdda_uri(device);
    let out = run("gio", &["mount", &uri]);
    let low = out.to_lowercase();
    if out.contains("Error") && !low.contains("already") && !low.contains("già") {
        // gio can print errors in localized form; try list anyway
        let list = list_cdda_tracks(device);
        if list.is_err() {
            return Err(out.trim().to_string());
        }
    }
    Ok(())
}

pub fn list_cdda_tracks(device: &str) -> Result<Vec<String>, String> {
    let uri = cdda_uri(device);
    let out = Command::new("gio")
        .args(["list", &uri])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let mut names: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    names.retain(|n| {
        let l = n.to_lowercase();
        l.ends_with(".wav")
            || l.ends_with(".mp3")
            || l.ends_with(".flac")
            || l.ends_with(".ogg")
            || l.starts_with("track")
            || l.starts_with("traccia")
    });
    Ok(names)
}

pub fn disc_state(device: &str) -> DiscState {
    let mut st = DiscState::default();
    let out = run("udisksctl", &["info", "-b", device]);
    for raw in out.lines() {
        let line = raw.trim();
        if let Some(v) = line.strip_prefix("IdLabel:") {
            let v = v.trim();
            if !v.is_empty() {
                st.label = Some(v.to_string());
            }
        } else if let Some(v) = line.strip_prefix("MountPoints:") {
            let v = v.trim();
            if !v.is_empty() {
                st.mountpoint = Some(v.to_string());
            }
        } else if let Some(v) = line.strip_prefix("IdType:") {
            let v = v.trim();
            if !v.is_empty() {
                st.fstype = Some(v.to_string());
            }
        } else if let Some(v) = line.strip_prefix("Size:") {
            let size = v
                .trim()
                .split_whitespace()
                .next()
                .unwrap_or("0")
                .parse::<u64>()
                .unwrap_or(0);
            if size > 0 {
                st.present = true;
            }
        } else if let Some(v) = line.strip_prefix("MediaAvailable:") {
            if v.trim().eq_ignore_ascii_case("true") {
                st.present = true;
            }
        }
    }
    if !st.present {
        let out = run("blkid", &[device]);
        if out.trim().lines().any(|l| !l.trim().is_empty()) {
            st.present = true;
            for raw in out.lines() {
                let line = raw.trim();
                if let Some(v) = line.split("LABEL=").nth(1) {
                    let v = v.trim_matches('"').split_whitespace().next().unwrap_or("");
                    if !v.is_empty() {
                        st.label = Some(v.to_string());
                    }
                }
            }
        }
    }
    st
}

pub fn find_mountpoint(device: &str) -> Option<String> {
    let out = run("lsblk", &["-no", "MOUNTPOINT", device]);
    for line in out.lines() {
        let line = line.trim();
        if !line.is_empty() {
            return Some(line.to_string());
        }
    }
    let out = run("udisksctl", &["info", "-b", device]);
    for raw in out.lines() {
        let line = raw.trim();
        if let Some(v) = line.strip_prefix("MountPoints:") {
            let v = v.trim();
            if !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

pub fn mount_data(device: &str) -> Result<Option<String>, String> {
    if let Some(mp) = find_mountpoint(device) {
        return Ok(Some(mp));
    }
    let out = run("udisksctl", &["mount", "-b", device]);
    if out.contains("Error") || out.contains("errore") {
        if let Some(mp) = find_mountpoint(device) {
            return Ok(Some(mp));
        }
        return Err(out.trim().to_string());
    }
    if let Some(mp) = find_mountpoint(device) {
        return Ok(Some(mp));
    }
    for token in out.split_whitespace() {
        if token.starts_with('/') {
            return Ok(Some(token.trim_end_matches('.').to_string()));
        }
    }
    Ok(None)
}

pub fn audio_ext(path: &Path) -> bool {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => matches!(
            ext.to_lowercase().as_str(),
            "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "aif" | "aiff"
        ),
        None => false,
    }
}

fn collect_audio(dir: &Path, base: &Path, out: &mut Vec<Track>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect_audio(&path, base, out);
        } else if audio_ext(&path) {
            let rel = path
                .strip_prefix(base)
                .unwrap_or(&path)
                .to_string_lossy()
                .to_string();
            out.push(Track {
                label: rel,
                source: path.to_string_lossy().to_string(),
                kind: TrackKind::File,
            });
        }
    }
}

pub fn scan_audio_files(mountpoint: &str) -> Vec<Track> {
    let base = PathBuf::from(mountpoint);
    let mut out = Vec::new();
    collect_audio(&base, &base, &mut out);
    out
}

pub fn eject(device: &str) -> Result<(), String> {
    let _ = run("udisksctl", &["unmount", "-b", device]);
    let _ = run("gio", &["mount", "-u", &cdda_uri(device)]);
    if run_ok("eject", &[device]) {
        return Ok(());
    }
    if run_ok("udisksctl", &["power-off", "-b", device]) {
        return Ok(());
    }
    Err("Espulsione fallita".to_string())
}

pub fn open_path(path: &str) {
    let _ = Command::new("xdg-open").arg(path).spawn();
}
