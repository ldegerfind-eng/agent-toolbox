use serde::Serialize;
use std::collections::HashMap;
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
    let _ = app.emit(
        "scan-progress",
        ScanProgress {
            scan_id: scan_id.into(),
            domain: domain.into(),
            scanned,
            current_path: current_path.into(),
            phase: phase.into(),
        },
    );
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
    use super::ScanControl;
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
}
