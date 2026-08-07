use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};

use crate::scan::is_directory_link;

use super::path::{canonicalize_existing, path_identity};
use super::types::{
    ArtifactCandidate, ArtifactCategory, ArtifactScanResult, ArtifactScanRoot, ArtifactScanWarning,
};

pub const MAX_ARTIFACT_SCAN_CANDIDATES: usize = 5_000;
pub const MAX_ARTIFACT_SCAN_ENTRIES: usize = 100_000;
pub const MAX_ARTIFACT_SCAN_DURATION: Duration = Duration::from_secs(60);
pub const MAX_ARTIFACT_FILE_SIZE: u64 = 2 * 1024 * 1024 * 1024;
const MAX_REPORTED_WARNINGS: usize = 100;

const SKIPPED_DIRECTORIES: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    ".cache",
    ".next",
    ".nuxt",
    ".turbo",
    "__pycache__",
    "build",
    "coverage",
    "dist",
    "node_modules",
    "out",
    "Program Files",
    "Program Files (x86)",
    "ProgramData",
    "$Recycle.Bin",
    "System Volume Information",
    "Windows",
    "target",
    "vendor",
];

#[derive(Debug, Clone, Copy)]
pub struct ScanLimits {
    pub max_candidates: usize,
    pub max_entries: usize,
    pub max_duration: Duration,
    pub max_file_size: u64,
}

impl Default for ScanLimits {
    fn default() -> Self {
        Self {
            max_candidates: MAX_ARTIFACT_SCAN_CANDIDATES,
            max_entries: MAX_ARTIFACT_SCAN_ENTRIES,
            max_duration: MAX_ARTIFACT_SCAN_DURATION,
            max_file_size: MAX_ARTIFACT_FILE_SIZE,
        }
    }
}

pub fn category_for_extension(extension: &str) -> Option<ArtifactCategory> {
    match extension
        .trim_start_matches('.')
        .to_ascii_lowercase()
        .as_str()
    {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" => Some(ArtifactCategory::Image),
        "md" | "txt" | "pdf" | "docx" => Some(ArtifactCategory::Document),
        "html" | "css" | "js" | "ts" | "tsx" | "py" | "rs" => Some(ArtifactCategory::Code),
        "json" | "csv" | "xlsx" => Some(ArtifactCategory::Data),
        "zip" => Some(ArtifactCategory::Archive),
        _ => None,
    }
}

pub fn extension_and_category(path: &Path) -> Option<(String, ArtifactCategory)> {
    let extension = path.extension()?.to_str()?;
    let category = category_for_extension(extension)?;
    Some((format!(".{}", extension.to_ascii_lowercase()), category))
}

pub fn is_direct_open_allowed(category: ArtifactCategory) -> bool {
    category != ArtifactCategory::Code
}

fn should_skip_directory(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            SKIPPED_DIRECTORIES
                .iter()
                .any(|skipped| name.eq_ignore_ascii_case(skipped))
        })
}

pub fn is_disallowed_system_root(path: &Path) -> bool {
    #[cfg(windows)]
    {
        let identity = path_identity(path);
        let mut protected = ["WINDIR", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"]
            .into_iter()
            .filter_map(|key| std::env::var_os(key).map(PathBuf::from))
            .map(|path| path_identity(&path))
            .collect::<Vec<_>>();
        if let Some(system_drive) = std::env::var_os("SystemDrive") {
            let drive = PathBuf::from(format!(
                "{}\\",
                system_drive.to_string_lossy().trim_end_matches(['\\', '/'])
            ));
            protected.push(path_identity(&drive.join("$Recycle.Bin")));
            protected.push(path_identity(&drive.join("System Volume Information")));
        }
        protected.into_iter().any(|system| {
            identity == system
                || identity.starts_with(&format!(
                    "{}{}",
                    system,
                    if system.contains('\\') { '\\' } else { '/' }
                ))
        })
    }
    #[cfg(not(windows))]
    {
        matches!(
            path.to_string_lossy().trim_end_matches('/'),
            "/bin" | "/boot" | "/dev" | "/etc" | "/proc" | "/sys" | "/usr" | "/var"
        )
    }
}

fn push_warning(
    warnings: &mut Vec<ArtifactScanWarning>,
    root_id: Option<&str>,
    code: &str,
    message: impl Into<String>,
) {
    if warnings.len() < MAX_REPORTED_WARNINGS {
        warnings.push(ArtifactScanWarning {
            root_id: root_id.map(str::to_string),
            code: code.to_string(),
            message: message.into(),
        });
    }
}

fn modified_at(metadata: &fs::Metadata) -> Result<String, String> {
    let modified = metadata
        .modified()
        .map_err(|error| format!("Unable to read the modification time: {}", error.kind()))?;
    Ok(DateTime::<Utc>::from(modified).to_rfc3339())
}

pub fn scan_roots_controlled<C, P>(
    scan_id: String,
    roots: Vec<ArtifactScanRoot>,
    existing_identities: HashSet<String>,
    limits: ScanLimits,
    cancelled: C,
    mut progress: P,
) -> ArtifactScanResult
where
    C: Fn() -> bool,
    P: FnMut(usize, usize, String),
{
    let started = Instant::now();
    let mut result = ArtifactScanResult {
        scan_id,
        scanned_root_ids: Vec::new(),
        checked_entries: 0,
        candidates: Vec::new(),
        complete: true,
        cancelled: false,
        warnings: Vec::new(),
    };
    let mut seen = HashSet::new();
    let mut stopped_by_limit = false;

    for root in roots {
        if cancelled() {
            result.cancelled = true;
            result.complete = false;
            break;
        }
        if started.elapsed() >= limits.max_duration {
            result.complete = false;
            push_warning(
                &mut result.warnings,
                None,
                "duration_limit",
                "The scan reached its 60 second time limit; narrow the selected roots",
            );
            break;
        }

        let canonical_root = match canonicalize_existing(Path::new(&root.path)) {
            Ok(path) => path,
            Err(_) => {
                push_warning(
                    &mut result.warnings,
                    Some(&root.id),
                    "root_unavailable",
                    "A configured scan root is unavailable",
                );
                result.complete = false;
                continue;
            }
        };
        match fs::symlink_metadata(&canonical_root) {
            Ok(metadata)
                if metadata.is_dir()
                    && !is_directory_link(&canonical_root, metadata.file_type().is_symlink()) => {}
            _ => {
                push_warning(
                    &mut result.warnings,
                    Some(&root.id),
                    "invalid_root",
                    "A configured scan root is not a readable real directory",
                );
                result.complete = false;
                continue;
            }
        }

        result.scanned_root_ids.push(root.id.clone());
        let mut directories = vec![canonical_root];
        while let Some(directory) = directories.pop() {
            if cancelled() {
                result.cancelled = true;
                result.complete = false;
                break;
            }
            if started.elapsed() >= limits.max_duration {
                result.complete = false;
                stopped_by_limit = true;
                push_warning(
                    &mut result.warnings,
                    Some(&root.id),
                    "duration_limit",
                    "The scan reached its 60 second time limit; narrow the selected roots",
                );
                break;
            }
            if result.checked_entries >= limits.max_entries {
                result.complete = false;
                stopped_by_limit = true;
                push_warning(
                    &mut result.warnings,
                    None,
                    "entry_limit",
                    format!(
                        "The scan stopped after checking {} entries; narrow the selected roots",
                        limits.max_entries
                    ),
                );
                break;
            }

            let entries = match fs::read_dir(&directory) {
                Ok(entries) => entries,
                Err(error) => {
                    push_warning(
                        &mut result.warnings,
                        Some(&root.id),
                        "directory_unreadable",
                        format!("A directory could not be read: {}", error.kind()),
                    );
                    result.complete = false;
                    continue;
                }
            };

            for entry in entries {
                if cancelled() {
                    result.cancelled = true;
                    result.complete = false;
                    break;
                }
                if started.elapsed() >= limits.max_duration {
                    result.complete = false;
                    stopped_by_limit = true;
                    push_warning(
                        &mut result.warnings,
                        Some(&root.id),
                        "duration_limit",
                        "The scan reached its 60 second time limit; narrow the selected roots",
                    );
                    break;
                }
                if result.checked_entries >= limits.max_entries {
                    result.complete = false;
                    stopped_by_limit = true;
                    push_warning(
                        &mut result.warnings,
                        None,
                        "entry_limit",
                        format!(
                            "The scan stopped after checking {} entries; narrow the selected roots",
                            limits.max_entries
                        ),
                    );
                    break;
                }

                result.checked_entries += 1;
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(error) => {
                        push_warning(
                            &mut result.warnings,
                            Some(&root.id),
                            "entry_unreadable",
                            format!("A directory entry could not be read: {}", error.kind()),
                        );
                        result.complete = false;
                        continue;
                    }
                };
                let path = entry.path();
                let current_name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("entry")
                    .to_string();
                progress(
                    result.checked_entries,
                    result.candidates.len(),
                    current_name.clone(),
                );
                let metadata = match fs::symlink_metadata(&path) {
                    Ok(metadata) => metadata,
                    Err(error) => {
                        push_warning(
                            &mut result.warnings,
                            Some(&root.id),
                            "metadata_unreadable",
                            format!("File metadata could not be read: {}", error.kind()),
                        );
                        result.complete = false;
                        continue;
                    }
                };
                if is_directory_link(&path, metadata.file_type().is_symlink()) {
                    continue;
                }
                if metadata.is_dir() {
                    if !should_skip_directory(&path) {
                        directories.push(path);
                    }
                    continue;
                }
                if !metadata.is_file() {
                    continue;
                }
                let Some((extension, category)) = extension_and_category(&path) else {
                    continue;
                };
                if !root.categories.contains(&category) {
                    continue;
                }
                if metadata.len() > limits.max_file_size {
                    push_warning(
                        &mut result.warnings,
                        Some(&root.id),
                        "file_size_limit",
                        "A supported file exceeded the 2 GiB candidate limit and was skipped",
                    );
                    result.complete = false;
                    continue;
                }
                if result.candidates.len() >= limits.max_candidates {
                    result.complete = false;
                    stopped_by_limit = true;
                    push_warning(
                        &mut result.warnings,
                        None,
                        "candidate_limit",
                        format!(
                            "The scan stopped after finding {} candidates; narrow the selected roots",
                            limits.max_candidates
                        ),
                    );
                    break;
                }

                let canonical = match canonicalize_existing(&path) {
                    Ok(path) => path,
                    Err(_) => {
                        push_warning(
                            &mut result.warnings,
                            Some(&root.id),
                            "candidate_unavailable",
                            "A candidate disappeared before its metadata could be recorded",
                        );
                        result.complete = false;
                        continue;
                    }
                };
                let identity = path_identity(&canonical);
                let already_exists = existing_identities.contains(&identity);
                let duplicate = !seen.insert(identity);
                let warning = if already_exists {
                    Some("Already in the artifact library".into())
                } else if duplicate {
                    Some("Duplicate candidate in this scan".into())
                } else {
                    None
                };
                let modified_at = match modified_at(&metadata) {
                    Ok(value) => value,
                    Err(message) => {
                        push_warning(
                            &mut result.warnings,
                            Some(&root.id),
                            "metadata_unreadable",
                            message,
                        );
                        result.complete = false;
                        continue;
                    }
                };
                result.candidates.push(ArtifactCandidate {
                    scan_root_id: root.id.clone(),
                    name: canonical
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("artifact")
                        .to_string(),
                    path: canonical.to_string_lossy().to_string(),
                    extension,
                    category,
                    source: root.source.clone(),
                    size_bytes: metadata.len(),
                    modified_at,
                    already_exists,
                    duplicate,
                    adoptable: !already_exists && !duplicate,
                    warning,
                });
                progress(
                    result.checked_entries,
                    result.candidates.len(),
                    current_name,
                );
            }

            if stopped_by_limit || result.cancelled {
                break;
            }
        }

        if stopped_by_limit || result.cancelled {
            break;
        }
    }

    if result.warnings.len() == MAX_REPORTED_WARNINGS {
        push_warning(
            &mut result.warnings,
            None,
            "warning_limit",
            "Additional scan warnings were suppressed",
        );
    }
    result
}

pub fn existing_path_identities(paths: impl IntoIterator<Item = String>) -> HashSet<String> {
    paths
        .into_iter()
        .map(PathBuf::from)
        .map(|path| path_identity(&path))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use uuid::Uuid;

    use super::*;

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let path = std::env::temp_dir()
                .join(format!("agent-toolbox-artifact-scan-{}", Uuid::new_v4()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn root(path: &Path) -> ArtifactScanRoot {
        ArtifactScanRoot {
            id: "root-1".into(),
            path: path.to_string_lossy().to_string(),
            source: "Codex".into(),
            enabled: true,
            categories: vec![
                ArtifactCategory::Image,
                ArtifactCategory::Document,
                ArtifactCategory::Code,
                ArtifactCategory::Data,
                ArtifactCategory::Archive,
            ],
            project_id: None,
            created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: "2026-01-01T00:00:00Z".into(),
        }
    }

    #[test]
    fn extension_mapping_is_case_insensitive_and_rejects_executables() {
        assert_eq!(
            category_for_extension(".PNG"),
            Some(ArtifactCategory::Image)
        );
        assert_eq!(category_for_extension("tsx"), Some(ArtifactCategory::Code));
        assert_eq!(category_for_extension("exe"), None);
        assert_eq!(category_for_extension("bat"), None);
    }

    #[test]
    fn explicit_system_directory_names_are_skipped() {
        assert!(should_skip_directory(Path::new("C:\\Windows")));
        assert!(should_skip_directory(Path::new("C:\\$Recycle.Bin")));
        assert!(!should_skip_directory(Path::new("C:\\work\\artifacts")));
    }

    #[cfg(windows)]
    #[test]
    fn scanner_does_not_follow_windows_directory_junctions() {
        let temp = TestDir::new();
        let external = temp.0.join("external");
        let root_path = temp.0.join("root");
        let junction = root_path.join("linked");
        fs::create_dir(&external).unwrap();
        fs::create_dir(&root_path).unwrap();
        fs::write(external.join("escaped.md"), b"must not scan").unwrap();
        let status = std::process::Command::new("cmd.exe")
            .args(["/C", "mklink", "/J"])
            .arg(&junction)
            .arg(&external)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "failed to create a temporary junction");

        let result = scan_roots_controlled(
            "junction".into(),
            vec![root(&root_path)],
            HashSet::new(),
            ScanLimits::default(),
            || false,
            |_, _, _| {},
        );

        assert!(result.candidates.is_empty());
    }

    #[test]
    fn scanner_filters_files_and_skips_generated_directories() {
        let temp = TestDir::new();
        fs::write(temp.0.join("image.PNG"), b"image").unwrap();
        fs::write(temp.0.join("program.exe"), b"danger").unwrap();
        fs::create_dir(temp.0.join("node_modules")).unwrap();
        fs::write(temp.0.join("node_modules").join("hidden.md"), b"skip").unwrap();
        fs::create_dir(temp.0.join("nested")).unwrap();
        fs::write(temp.0.join("nested").join("readme.md"), b"doc").unwrap();

        let mut progress_updates = Vec::new();
        let result = scan_roots_controlled(
            "scan".into(),
            vec![root(&temp.0)],
            HashSet::new(),
            ScanLimits::default(),
            || false,
            |checked, candidates, current| {
                progress_updates.push((checked, candidates, current));
            },
        );

        assert!(result.complete);
        assert_eq!(result.candidates.len(), 2);
        assert_eq!(
            progress_updates
                .iter()
                .map(|(_, candidates, _)| *candidates)
                .max(),
            Some(2)
        );
        assert_eq!(
            progress_updates
                .iter()
                .map(|(checked, _, _)| *checked)
                .max(),
            Some(result.checked_entries)
        );
        assert!(result
            .candidates
            .iter()
            .all(|candidate| candidate.extension != ".exe"));
    }

    #[test]
    fn candidate_limit_and_cancellation_return_partial_results() {
        let temp = TestDir::new();
        fs::write(temp.0.join("one.md"), b"one").unwrap();
        fs::write(temp.0.join("two.md"), b"two").unwrap();
        let limited = scan_roots_controlled(
            "limited".into(),
            vec![root(&temp.0)],
            HashSet::new(),
            ScanLimits {
                max_candidates: 1,
                ..ScanLimits::default()
            },
            || false,
            |_, _, _| {},
        );
        assert!(!limited.complete);
        assert_eq!(limited.candidates.len(), 1);
        assert!(limited
            .warnings
            .iter()
            .any(|warning| warning.code == "candidate_limit"));

        let checks = AtomicUsize::new(0);
        let cancelled = scan_roots_controlled(
            "cancelled".into(),
            vec![root(&temp.0)],
            HashSet::new(),
            ScanLimits::default(),
            || checks.fetch_add(1, Ordering::Relaxed) > 1,
            |_, _, _| {},
        );
        assert!(cancelled.cancelled);
        assert!(!cancelled.complete);
    }

    #[test]
    fn unavailable_root_warns_without_losing_other_root_results() {
        let temp = TestDir::new();
        fs::write(temp.0.join("kept.json"), b"{}").unwrap();
        let mut missing = root(&temp.0.join("missing"));
        missing.id = "missing".into();
        let result = scan_roots_controlled(
            "scan".into(),
            vec![missing, root(&temp.0)],
            HashSet::new(),
            ScanLimits::default(),
            || false,
            |_, _, _| {},
        );
        assert_eq!(result.candidates.len(), 1);
        assert!(!result.complete);
        assert!(result
            .warnings
            .iter()
            .any(|warning| warning.code == "root_unavailable"));
    }

    #[test]
    fn entry_duration_and_file_size_limits_are_explicit() {
        let temp = TestDir::new();
        fs::write(temp.0.join("large.md"), b"too large").unwrap();
        let size_limited = scan_roots_controlled(
            "size".into(),
            vec![root(&temp.0)],
            HashSet::new(),
            ScanLimits {
                max_file_size: 1,
                ..ScanLimits::default()
            },
            || false,
            |_, _, _| {},
        );
        assert!(!size_limited.complete);
        assert!(size_limited
            .warnings
            .iter()
            .any(|warning| warning.code == "file_size_limit"));

        let entry_limited = scan_roots_controlled(
            "entries".into(),
            vec![root(&temp.0)],
            HashSet::new(),
            ScanLimits {
                max_entries: 0,
                ..ScanLimits::default()
            },
            || false,
            |_, _, _| {},
        );
        assert!(entry_limited
            .warnings
            .iter()
            .any(|warning| warning.code == "entry_limit"));

        let duration_limited = scan_roots_controlled(
            "duration".into(),
            vec![root(&temp.0)],
            HashSet::new(),
            ScanLimits {
                max_duration: Duration::ZERO,
                ..ScanLimits::default()
            },
            || false,
            |_, _, _| {},
        );
        assert!(duration_limited
            .warnings
            .iter()
            .any(|warning| warning.code == "duration_limit"));
    }
}
