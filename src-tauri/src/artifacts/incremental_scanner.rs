use std::collections::{HashMap, HashSet};

use super::path::path_identity;
use super::scanner::{scan_roots_controlled, ScanLimits};
use super::types::{
    Artifact, ArtifactChangeCandidate, ArtifactChangeKind, ArtifactIncrementalScanResult,
    ArtifactScanRoot,
};

pub fn scan_incremental_controlled<C, P>(
    scan_id: String,
    roots: Vec<ArtifactScanRoot>,
    artifacts: Vec<Artifact>,
    limits: ScanLimits,
    cancelled: C,
    progress: P,
) -> ArtifactIncrementalScanResult
where
    C: Fn() -> bool,
    P: FnMut(usize, usize, String),
{
    let selected_root_ids = roots
        .iter()
        .map(|root| root.id.clone())
        .collect::<HashSet<_>>();
    let all_existing = artifacts
        .into_iter()
        .map(|artifact| (path_identity(artifact.path.as_ref()), artifact))
        .collect::<HashMap<_, _>>();
    let selected_existing = all_existing
        .iter()
        .filter(|(_, artifact)| selected_root_ids.contains(&artifact.source_root_id))
        .map(|(identity, artifact)| (identity.clone(), artifact.clone()))
        .collect::<HashMap<_, _>>();
    let existing_identities = all_existing.keys().cloned().collect::<HashSet<_>>();
    let scan = scan_roots_controlled(
        scan_id,
        roots,
        existing_identities,
        limits,
        cancelled,
        progress,
    );
    let mut seen = HashSet::new();
    let mut candidates = Vec::with_capacity(scan.candidates.len());
    for mut candidate in scan.candidates {
        let identity = path_identity(candidate.path.as_ref());
        seen.insert(identity.clone());
        let selected_known = selected_existing.get(&identity);
        let known = selected_known.or_else(|| all_existing.get(&identity));
        let kind = match selected_known {
            Some(artifact)
                if artifact.size_bytes != candidate.size_bytes
                    || artifact.modified_at != candidate.modified_at
                    || artifact.extension != candidate.extension
                    || artifact.category != candidate.category =>
            {
                ArtifactChangeKind::Changed
            }
            Some(_) => ArtifactChangeKind::Existing,
            None if known.is_some() => ArtifactChangeKind::Existing,
            None => ArtifactChangeKind::Added,
        };
        candidate.already_exists = known.is_some();
        candidate.adoptable = kind != ArtifactChangeKind::Existing && !candidate.duplicate;
        candidate.warning = match kind {
            ArtifactChangeKind::Added => candidate.warning,
            ArtifactChangeKind::Changed => Some("Metadata changed since the last scan".into()),
            ArtifactChangeKind::Existing => Some("Already up to date".into()),
        };
        candidates.push(ArtifactChangeCandidate {
            kind,
            artifact_id: known.map(|artifact| artifact.id.clone()),
            previous_size_bytes: known.map(|artifact| artifact.size_bytes),
            previous_modified_at: known.map(|artifact| artifact.modified_at.clone()),
            previous_extension: known.map(|artifact| artifact.extension.clone()),
            candidate,
        });
    }
    let missing_ids = if scan.complete {
        selected_existing
            .into_iter()
            .filter_map(|(identity, artifact)| (!seen.contains(&identity)).then_some(artifact.id))
            .collect()
    } else {
        Vec::new()
    };
    ArtifactIncrementalScanResult {
        scan_id: scan.scan_id,
        scanned_root_ids: scan.scanned_root_ids,
        checked_entries: scan.checked_entries,
        candidates,
        missing_ids,
        complete: scan.complete,
        cancelled: scan.cancelled,
        warnings: scan.warnings,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use chrono::Utc;
    use uuid::Uuid;

    use super::*;
    use crate::artifacts::store::{new_artifact, NewArtifact};
    use crate::artifacts::types::{ArtifactCategory, ArtifactScanRoot};

    #[test]
    fn incremental_scan_classifies_added_changed_existing_and_missing() {
        let root_path =
            std::env::temp_dir().join(format!("artifact-incremental-{}", Uuid::new_v4()));
        fs::create_dir_all(&root_path).unwrap();
        let existing_path = root_path.join("existing.md");
        let changed_path = root_path.join("changed.md");
        let added_path = root_path.join("added.md");
        fs::write(&existing_path, "same").unwrap();
        fs::write(&changed_path, "changed-now").unwrap();
        fs::write(&added_path, "new").unwrap();
        let root = ArtifactScanRoot {
            id: "root-1".into(),
            path: root_path.to_string_lossy().to_string(),
            source: "Codex".into(),
            enabled: true,
            categories: vec![ArtifactCategory::Document],
            project_id: None,
            created_at: Utc::now().to_rfc3339(),
            updated_at: Utc::now().to_rfc3339(),
        };
        let metadata = fs::metadata(&existing_path).unwrap();
        let existing_modified = metadata
            .modified()
            .map(chrono::DateTime::<Utc>::from)
            .unwrap()
            .to_rfc3339();
        let existing = new_artifact(NewArtifact {
            name: "existing.md".into(),
            path: existing_path.to_string_lossy().to_string(),
            extension: ".md".into(),
            category: ArtifactCategory::Document,
            source: "Codex".into(),
            source_root_id: "root-1".into(),
            size_bytes: metadata.len(),
            modified_at: existing_modified,
        });
        let changed = new_artifact(NewArtifact {
            name: "changed.md".into(),
            path: changed_path.to_string_lossy().to_string(),
            extension: ".md".into(),
            category: ArtifactCategory::Document,
            source: "Codex".into(),
            source_root_id: "root-1".into(),
            size_bytes: 1,
            modified_at: "2020-01-01T00:00:00Z".into(),
        });
        let missing = new_artifact(NewArtifact {
            name: "missing.md".into(),
            path: root_path.join("missing.md").to_string_lossy().to_string(),
            extension: ".md".into(),
            category: ArtifactCategory::Document,
            source: "Codex".into(),
            source_root_id: "root-1".into(),
            size_bytes: 1,
            modified_at: "2020-01-01T00:00:00Z".into(),
        });
        let missing_id = missing.id.clone();
        let result = scan_incremental_controlled(
            "scan".into(),
            vec![root],
            vec![existing, changed, missing],
            ScanLimits::default(),
            || false,
            |_, _, _| {},
        );
        assert!(result
            .candidates
            .iter()
            .any(|candidate| candidate.kind == ArtifactChangeKind::Added));
        assert!(result
            .candidates
            .iter()
            .any(|candidate| candidate.kind == ArtifactChangeKind::Changed));
        assert!(result
            .candidates
            .iter()
            .any(|candidate| candidate.kind == ArtifactChangeKind::Existing));
        assert_eq!(result.missing_ids, vec![missing_id]);
        let _ = fs::remove_dir_all(root_path);
    }

    #[test]
    fn incremental_scan_marks_paths_managed_by_another_root_as_existing() {
        let root_path =
            std::env::temp_dir().join(format!("artifact-cross-root-{}", Uuid::new_v4()));
        let child_path = root_path.join("child");
        fs::create_dir_all(&child_path).unwrap();
        let file_path = child_path.join("managed.md");
        fs::write(&file_path, "managed").unwrap();
        let metadata = fs::metadata(&file_path).unwrap();
        let modified_at = metadata
            .modified()
            .map(chrono::DateTime::<Utc>::from)
            .unwrap()
            .to_rfc3339();
        let existing = new_artifact(NewArtifact {
            name: "managed.md".into(),
            path: file_path.to_string_lossy().to_string(),
            extension: ".md".into(),
            category: ArtifactCategory::Document,
            source: "Parent".into(),
            source_root_id: "parent-root".into(),
            size_bytes: metadata.len(),
            modified_at,
        });
        let child_root = ArtifactScanRoot {
            id: "child-root".into(),
            path: child_path.to_string_lossy().to_string(),
            source: "Child".into(),
            enabled: true,
            categories: vec![ArtifactCategory::Document],
            project_id: None,
            created_at: Utc::now().to_rfc3339(),
            updated_at: Utc::now().to_rfc3339(),
        };

        let result = scan_incremental_controlled(
            "cross-root".into(),
            vec![child_root],
            vec![existing],
            ScanLimits::default(),
            || false,
            |_, _, _| {},
        );

        assert_eq!(result.candidates.len(), 1);
        assert_eq!(result.candidates[0].kind, ArtifactChangeKind::Existing);
        assert!(result.candidates[0].candidate.already_exists);
        assert!(!result.candidates[0].candidate.adoptable);
        assert!(result.missing_ids.is_empty());
        let _ = fs::remove_dir_all(root_path);
    }
}
