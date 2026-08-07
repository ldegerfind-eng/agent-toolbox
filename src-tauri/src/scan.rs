use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use tauri::Emitter;

#[derive(Default)]
pub struct ScanControl {
    active: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl ScanControl {
    pub fn start(&self, scan_id: &str) -> Result<Arc<AtomicBool>, String> {
        let mut active = self.active.lock().map_err(|error| error.to_string())?;
        if active.contains_key(scan_id) {
            return Err("A scan with this identifier is already running".into());
        }
        let token = Arc::new(AtomicBool::new(false));
        active.insert(scan_id.to_string(), token.clone());
        Ok(token)
    }

    pub fn finish(&self, scan_id: &str) {
        if let Ok(mut active) = self.active.lock() {
            active.remove(scan_id);
        }
    }

    pub fn cancel(&self, scan_id: &str) -> Result<bool, String> {
        let active = self.active.lock().map_err(|error| error.to_string())?;
        if let Some(token) = active.get(scan_id) {
            token.store(true, Ordering::Relaxed);
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub scan_id: String,
    pub domain: String,
    pub scanned: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidates: Option<usize>,
    pub current_path: String,
    pub phase: String,
}

pub fn emit_progress(
    app: &tauri::AppHandle,
    scan_id: &str,
    domain: &str,
    scanned: usize,
    current_path: impl Into<String>,
    phase: &str,
) {
    emit_progress_with_candidates(app, scan_id, domain, scanned, None, current_path, phase);
}

pub fn emit_progress_with_candidates(
    app: &tauri::AppHandle,
    scan_id: &str,
    domain: &str,
    scanned: usize,
    candidates: Option<usize>,
    current_path: impl Into<String>,
    phase: &str,
) {
    let _ = app.emit(
        "scan-progress",
        ScanProgress {
            scan_id: scan_id.into(),
            domain: domain.into(),
            scanned,
            candidates,
            current_path: current_path.into(),
            phase: phase.into(),
        },
    );
}

#[cfg(windows)]
pub(crate) fn is_directory_link(path: &Path, is_symlink: bool) -> bool {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    is_symlink
        || std::fs::symlink_metadata(path)
            .map(|metadata| metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
            .unwrap_or(true)
}

#[cfg(not(windows))]
pub(crate) fn is_directory_link(_path: &Path, is_symlink: bool) -> bool {
    is_symlink
}

#[cfg(windows)]
pub(crate) fn local_fixed_drive_roots() -> Vec<PathBuf> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};

    const DRIVE_FIXED: u32 = 3;
    let drive_mask = unsafe { GetLogicalDrives() };
    let mut roots = (0..26)
        .filter(|index| drive_mask & (1 << index) != 0)
        .filter_map(|index| {
            let letter = (b'A' + index as u8) as char;
            let root = format!("{letter}:\\");
            let mut wide_root = root.encode_utf16().collect::<Vec<_>>();
            wide_root.push(0);
            (unsafe { GetDriveTypeW(wide_root.as_ptr()) } == DRIVE_FIXED)
                .then(|| PathBuf::from(root))
        })
        .collect::<Vec<_>>();
    let system_root = std::env::var("SystemDrive")
        .ok()
        .map(|drive| format!("{}\\", drive.trim_end_matches(['\\', '/'])));
    if let Some(system_root) = system_root {
        roots.sort_by_key(|root| root.to_string_lossy().eq_ignore_ascii_case(&system_root));
    }
    roots
}

#[cfg(not(windows))]
pub(crate) fn local_fixed_drive_roots() -> Vec<PathBuf> {
    vec![PathBuf::from("/")]
}

#[tauri::command]
pub async fn cancel_scan(
    state: tauri::State<'_, ScanControl>,
    scan_id: String,
) -> Result<bool, String> {
    state.cancel(&scan_id)
}

#[cfg(test)]
mod tests {
    use super::{ScanControl, ScanProgress};
    use std::sync::atomic::Ordering;

    #[test]
    fn cancellation_reaches_the_active_scan_and_is_cleaned_up() {
        let control = ScanControl::default();
        let token = control.start("scan-1").unwrap();
        assert!(!token.load(Ordering::Relaxed));
        assert!(control.cancel("scan-1").unwrap());
        assert!(token.load(Ordering::Relaxed));
        control.finish("scan-1");
        assert!(!control.cancel("scan-1").unwrap());
    }

    #[test]
    fn duplicate_scan_identifiers_are_rejected() {
        let control = ScanControl::default();
        control.start("scan-1").unwrap();
        assert!(control.start("scan-1").is_err());
    }

    #[test]
    fn progress_candidate_count_is_optional_for_backward_compatibility() {
        let artifact = serde_json::to_value(ScanProgress {
            scan_id: "scan-1".into(),
            domain: "artifacts".into(),
            scanned: 12,
            candidates: Some(3),
            current_path: "artifact.md".into(),
            phase: "incremental".into(),
        })
        .unwrap();
        assert_eq!(artifact["candidates"], 3);

        let tools = serde_json::to_value(ScanProgress {
            scan_id: "scan-2".into(),
            domain: "tools".into(),
            scanned: 2,
            candidates: None,
            current_path: "tool".into(),
            phase: "scanning".into(),
        })
        .unwrap();
        assert!(tools.get("candidates").is_none());
    }
}
