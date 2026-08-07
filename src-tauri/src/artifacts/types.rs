use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactCategory {
    Image,
    Document,
    Code,
    Data,
    Archive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactStatus {
    Healthy,
    Missing,
    Inaccessible,
    TypeChanged,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Artifact {
    pub id: String,
    pub name: String,
    pub path: String,
    pub extension: String,
    pub category: ArtifactCategory,
    pub source: String,
    pub source_root_id: String,
    pub size_bytes: u64,
    pub modified_at: String,
    pub status: ArtifactStatus,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub is_favorite: bool,
    #[serde(default)]
    pub last_seen_at: String,
    #[serde(default)]
    pub preview_status: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactScanRoot {
    pub id: String,
    pub path: String,
    pub source: String,
    pub enabled: bool,
    pub categories: Vec<ArtifactCategory>,
    #[serde(default)]
    pub project_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactScanRootInput {
    pub id: Option<String>,
    pub path: String,
    pub source: String,
    pub enabled: bool,
    pub categories: Vec<ArtifactCategory>,
    #[serde(default)]
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactPreferences {
    pub roots: Vec<ArtifactScanRoot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactCandidate {
    pub scan_root_id: String,
    pub name: String,
    pub path: String,
    pub extension: String,
    pub category: ArtifactCategory,
    pub source: String,
    pub size_bytes: u64,
    pub modified_at: String,
    pub already_exists: bool,
    pub duplicate: bool,
    pub adoptable: bool,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactScanWarning {
    pub root_id: Option<String>,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactScanResult {
    pub scan_id: String,
    pub scanned_root_ids: Vec<String>,
    pub checked_entries: usize,
    pub candidates: Vec<ArtifactCandidate>,
    pub complete: bool,
    pub cancelled: bool,
    pub warnings: Vec<ArtifactScanWarning>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactSortBy {
    Name,
    ModifiedAt,
    SizeBytes,
    CreatedAt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactView {
    All,
    RecentAdded,
    RecentModified,
    Invalid,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortDirection {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactListQuery {
    pub page: usize,
    pub page_size: usize,
    pub search: Option<String>,
    #[serde(default)]
    pub categories: Vec<ArtifactCategory>,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub statuses: Vec<ArtifactStatus>,
    pub project_id: Option<String>,
    #[serde(default)]
    pub unclassified_only: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub favorite_only: bool,
    pub view: Option<ArtifactView>,
    pub sort_by: ArtifactSortBy,
    pub sort_direction: SortDirection,
}

impl Default for ArtifactListQuery {
    fn default() -> Self {
        Self {
            page: 1,
            page_size: 50,
            search: None,
            categories: Vec::new(),
            sources: Vec::new(),
            statuses: Vec::new(),
            project_id: None,
            unclassified_only: false,
            tags: Vec::new(),
            favorite_only: false,
            view: None,
            sort_by: ArtifactSortBy::CreatedAt,
            sort_direction: SortDirection::Desc,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactListResult {
    pub items: Vec<Artifact>,
    pub total: usize,
    pub page: usize,
    pub page_size: usize,
    pub sources: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanArtifactsRequest {
    pub scan_id: String,
    pub root_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdoptArtifactCandidatesRequest {
    pub candidates: Vec<ArtifactCandidate>,
    pub selected_indices: Vec<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshArtifactHealthRequest {
    #[serde(default)]
    pub ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactProject {
    pub id: String,
    pub name: String,
    pub description: String,
    pub color: String,
    #[serde(default)]
    pub root_count: usize,
    #[serde(default)]
    pub artifact_count: usize,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactProjectInput {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactProjectListQuery {
    pub page: usize,
    pub page_size: usize,
    pub search: Option<String>,
}

impl Default for ArtifactProjectListQuery {
    fn default() -> Self {
        Self {
            page: 1,
            page_size: 100,
            search: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactProjectListResult {
    pub items: Vec<ArtifactProject>,
    pub total: usize,
    pub page: usize,
    pub page_size: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateArtifactProjectRequest {
    pub id: String,
    pub input: ArtifactProjectInput,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignArtifactRootProjectRequest {
    pub root_id: String,
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateArtifactMetadataRequest {
    pub id: String,
    pub project_id: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub note: String,
    pub is_favorite: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactChangeKind {
    Added,
    Changed,
    Existing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactChangeCandidate {
    pub kind: ArtifactChangeKind,
    pub artifact_id: Option<String>,
    pub candidate: ArtifactCandidate,
    pub previous_size_bytes: Option<u64>,
    pub previous_modified_at: Option<String>,
    pub previous_extension: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactIncrementalScanResult {
    pub scan_id: String,
    pub scanned_root_ids: Vec<String>,
    pub checked_entries: usize,
    pub candidates: Vec<ArtifactChangeCandidate>,
    pub missing_ids: Vec<String>,
    pub complete: bool,
    pub cancelled: bool,
    pub warnings: Vec<ArtifactScanWarning>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdoptArtifactChangesRequest {
    pub candidates: Vec<ArtifactChangeCandidate>,
    pub selected_indices: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactPreviewUnavailableReason {
    Missing,
    Inaccessible,
    TypeChanged,
    NotImage,
    UnsupportedFormat,
    ContentMismatch,
    TooLarge,
    ReadFailed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ArtifactPreview {
    Ready {
        artifact_id: String,
        mime_type: String,
        data_url: String,
    },
    Unavailable {
        artifact_id: String,
        reason: ArtifactPreviewUnavailableReason,
    },
}
