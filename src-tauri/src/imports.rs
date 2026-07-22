use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportPreviewItem {
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    pub source: String,
    pub preview: Option<String>,
    pub status: String,
    pub message: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ImportPreviewResult {
    pub items: Vec<ImportPreviewItem>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

pub fn selected_indexes(total: usize, selected: Option<Vec<usize>>) -> Result<Vec<usize>, String> {
    let mut indexes = selected.unwrap_or_else(|| (0..total).collect());
    indexes.sort_unstable();
    indexes.dedup();
    if indexes.iter().any(|index| *index >= total) {
        return Err("Import selection contains an out-of-range item".into());
    }
    Ok(indexes)
}
