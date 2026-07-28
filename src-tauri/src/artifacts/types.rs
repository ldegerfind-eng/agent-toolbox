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
