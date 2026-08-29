use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{Map, Value};

use super::path_service::{
    expand_home, is_descendant_or_same, normalize_display_path, normalize_path_key, path_segments,
    relative_display_path, resolve_real_path,
};
use super::workspace_types::{
    AiToolAdapter, GlobalSkillWorkspace, ProjectSkill, ProjectToolGroup, ProjectWorkspace,
    ScanError, ScanErrorStage, SkillWorkspaceSnapshot, ToolSkillRoot, WorkspaceSource,
    WorkspaceSourceType,
};

const SKIPPED_DIRECTORIES: &[&str] = &[
    ".git",
    "node_modules",
    ".next",
    "dist",
    "build",
    "out",
    "target",
    "coverage",
    ".cache",
    "__pycache__",
    ".venv",
    "venv",
    "tmp",
    "temp",
    "system volume information",
    "$recycle.bin",
];
const MAX_SCANNED_DIRECTORIES: usize = 100_000;
const MAX_SCANNED_SKILLS: usize = 5_000;
const MAX_FRONTMATTER_SCAN_BYTES: u64 = 1024 * 1024;
const UNCLASSIFIED_TOOL_KEY: &str = "workspace-unclassified";

#[derive(Default)]
pub struct SkillWorkspaceSnapshotRegistry {
    state: Mutex<SnapshotRegistryState>,
}

#[derive(Default)]
struct SnapshotRegistryState {
    snapshots: HashMap<String, SkillWorkspaceSnapshot>,
    generation: u64,
}

impl SkillWorkspaceSnapshotRegistry {
    pub fn begin_scan(&self) -> Result<u64, String> {
        let mut state = self.state.lock().map_err(|error| error.to_string())?;
        state.generation = state.generation.wrapping_add(1);
        Ok(state.generation)
    }

    pub fn invalidate(&self) -> Result<(), String> {
        let mut state = self.state.lock().map_err(|error| error.to_string())?;
        state.generation = state.generation.wrapping_add(1);
        state.snapshots.clear();
        Ok(())
    }

    pub fn publish(
        &self,
        generation: u64,
        snapshot: SkillWorkspaceSnapshot,
    ) -> Result<bool, String> {
        let mut state = self.state.lock().map_err(|error| error.to_string())?;
        if state.generation != generation {
            return Ok(false);
        }
        state.snapshots.clear();
        state
            .snapshots
            .insert(snapshot.snapshot_id.clone(), snapshot);
        Ok(true)
    }

    #[cfg(test)]
    pub fn replace(&self, snapshot: SkillWorkspaceSnapshot) -> Result<(), String> {
        let generation = self.begin_scan()?;
        self.publish(generation, snapshot).map(|_| ())
    }

    pub fn get(&self, snapshot_id: &str) -> Result<SkillWorkspaceSnapshot, String> {
        self.state
            .lock()
            .map_err(|error| error.to_string())?
            .snapshots
            .get(snapshot_id)
            .cloned()
            .ok_or_else(|| {
                "The scan snapshot is no longer available. Scan again before opening a location."
                    .into()
            })
    }
}

#[derive(Default)]
struct ScanMetrics {
    directory_visits: usize,
    scanned_directory_keys: HashSet<String>,
    discovered_roots: usize,
    discovered_skills: usize,
    truncated: bool,
}

impl ScanMetrics {
    fn reached_directory_limit(&self, directory_limit: usize) -> bool {
        self.directory_visits >= directory_limit
    }

    fn record_entry_visit(&mut self) {
        self.directory_visits += 1;
    }

    fn record_directory_visit(&mut self, directory: &Path) {
        self.directory_visits += 1;
        self.record_unique_directory(directory);
    }

    fn record_unique_directory(&mut self, directory: &Path) {
        self.scanned_directory_keys
            .insert(normalize_path_key(directory));
    }

    fn scanned_directories(&self) -> usize {
        self.scanned_directory_keys.len()
    }
}

#[derive(Clone)]
struct DiscoveredProject {
    project_id: String,
    project_name: String,
    project_root: PathBuf,
    source_type: WorkspaceSourceType,
    scan_root: Option<String>,
}

#[derive(Clone)]
struct DiscoveredToolRoot {
    root: ToolSkillRoot,
    adapter: AiToolAdapter,
    real_root: PathBuf,
    include_root_skill: bool,
}

pub fn scan_workspaces(
    sources: &[WorkspaceSource],
    adapters: &[AiToolAdapter],
    cancelled: impl Fn() -> bool,
    progress: impl FnMut(usize, usize, &Path, &str),
) -> Result<SkillWorkspaceSnapshot, String> {
    scan_workspaces_with_directory_limit(
        sources,
        adapters,
        MAX_SCANNED_DIRECTORIES,
        cancelled,
        progress,
    )
}

fn scan_workspaces_with_directory_limit(
    sources: &[WorkspaceSource],
    adapters: &[AiToolAdapter],
    directory_limit: usize,
    cancelled: impl Fn() -> bool,
    mut progress: impl FnMut(usize, usize, &Path, &str),
) -> Result<SkillWorkspaceSnapshot, String> {
    let enabled_adapters = validated_enabled_adapters(adapters)?;
    let mut metrics = ScanMetrics::default();
    let mut warnings = Vec::new();
    let mut projects = discover_projects(sources, &mut metrics, directory_limit, &mut warnings)?;
    projects.sort_by(|left, right| {
        left.project_name
            .to_lowercase()
            .cmp(&right.project_name.to_lowercase())
            .then(left.project_id.cmp(&right.project_id))
    });

    let mut project_workspaces = Vec::new();
    for project in projects {
        ensure_not_cancelled(&cancelled)?;
        progress(
            metrics.scanned_directories(),
            metrics.discovered_skills,
            &project.project_root,
            "project",
        );
        let mut errors = Vec::new();
        let roots = discover_tool_roots(
            &project,
            &enabled_adapters,
            &mut metrics,
            directory_limit,
            &cancelled,
            &mut progress,
            &mut errors,
        );
        let mut skills = Vec::new();
        for root in &roots {
            ensure_not_cancelled(&cancelled)?;
            skills.extend(scan_skill_root(
                &project,
                root,
                &mut metrics,
                directory_limit,
                &cancelled,
                &mut progress,
                &mut errors,
            ));
        }
        let skills = deduplicate_skills(skills);
        project_workspaces.push(assemble_project(project, roots, skills, errors));
    }

    ensure_not_cancelled(&cancelled)?;
    let global_skills = scan_global_skill_roots(
        &enabled_adapters,
        &mut metrics,
        directory_limit,
        &cancelled,
        &mut progress,
        &mut warnings,
    );

    ensure_not_cancelled(&cancelled)?;
    Ok(SkillWorkspaceSnapshot {
        snapshot_id: uuid::Uuid::new_v4().to_string(),
        scanned_at: chrono::Utc::now().to_rfc3339(),
        projects: project_workspaces,
        global_skills,
        warnings,
        complete: !metrics.truncated,
        scanned_directories: metrics.scanned_directories(),
    })
}

fn validated_enabled_adapters(adapters: &[AiToolAdapter]) -> Result<Vec<AiToolAdapter>, String> {
    let mut keys = HashSet::new();
    let mut enabled = Vec::new();
    for adapter in adapters.iter().filter(|adapter| adapter.enabled) {
        let key = adapter.key.trim().to_ascii_lowercase();
        if key.is_empty() || !keys.insert(key) {
            return Err("Enabled AI tool keys must be unique and non-empty".into());
        }
        if adapter.display_name.trim().is_empty() {
            return Err(format!("AI tool {} must have a display name", adapter.key));
        }
        for pattern in &adapter.project_skill_patterns {
            path_segments(pattern)?;
        }
        enabled.push(adapter.clone());
    }
    enabled.sort_by(|left, right| left.order.cmp(&right.order).then(left.key.cmp(&right.key)));
    Ok(enabled)
}

fn discover_projects(
    sources: &[WorkspaceSource],
    metrics: &mut ScanMetrics,
    directory_limit: usize,
    warnings: &mut Vec<String>,
) -> Result<Vec<DiscoveredProject>, String> {
    let mut projects = HashMap::new();
    for source in sources.iter().filter(|source| source.enabled) {
        let source_path = match resolve_real_path(&expand_home(&source.path)?) {
            Ok(path) if path.is_dir() => path,
            Ok(path) => {
                warnings.push(format!(
                    "Workspace source is not a directory: {}",
                    path.display()
                ));
                continue;
            }
            Err(error) => {
                warnings.push(error);
                continue;
            }
        };
        let candidates = match source.source_type {
            WorkspaceSourceType::ManualProject => vec![source_path.clone()],
            WorkspaceSourceType::ScanRoot => match std::fs::read_dir(&source_path) {
                Ok(entries) => {
                    let mut candidates = Vec::new();
                    for entry in entries.flatten() {
                        if metrics.reached_directory_limit(directory_limit) {
                            metrics.truncated = true;
                            warnings.push(format!(
                                "Stopped after {directory_limit} directories while enumerating workspace projects"
                            ));
                            break;
                        }
                        metrics.record_entry_visit();
                        let Ok(metadata) = std::fs::symlink_metadata(entry.path()) else {
                            continue;
                        };
                        if is_link_or_reparse_point(&entry.path(), &metadata) {
                            warnings.push(format!(
                                "Ignored linked workspace project: {}",
                                entry.path().display()
                            ));
                            continue;
                        }
                        let name = entry.file_name().to_string_lossy().to_string();
                        if !metadata.is_dir() || is_skipped_directory(&name) {
                            continue;
                        }
                        match resolve_real_path(&entry.path()) {
                            Ok(path) if is_descendant_or_same(&path, &source_path) => {
                                metrics.record_unique_directory(&path);
                                candidates.push(path)
                            }
                            Ok(path) => warnings.push(format!(
                                "Ignored workspace project outside scan root: {} resolves to {}",
                                entry.path().display(),
                                path.display()
                            )),
                            Err(error) => warnings.push(error),
                        }
                    }
                    candidates
                }
                Err(error) => {
                    warnings.push(format!(
                        "Cannot read workspace collection {}: {error}",
                        source_path.display()
                    ));
                    Vec::new()
                }
            },
        };
        for project_root in candidates {
            let project_id = normalize_path_key(&project_root);
            let project_name = project_root
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default()
                .to_string();
            if project_name.is_empty() {
                warnings.push(format!(
                    "Ignored unnamed project root {}",
                    project_root.display()
                ));
                continue;
            }
            let project = DiscoveredProject {
                project_id: project_id.clone(),
                project_name,
                project_root: project_root.clone(),
                source_type: source.source_type.clone(),
                scan_root: matches!(source.source_type, WorkspaceSourceType::ScanRoot)
                    .then(|| normalize_display_path(&source_path)),
            };
            projects.entry(project_id).or_insert(project);
        }
    }
    Ok(projects.into_values().collect())
}

fn discover_tool_roots(
    project: &DiscoveredProject,
    adapters: &[AiToolAdapter],
    metrics: &mut ScanMetrics,
    directory_limit: usize,
    cancelled: &impl Fn() -> bool,
    progress: &mut impl FnMut(usize, usize, &Path, &str),
    errors: &mut Vec<ScanError>,
) -> Vec<DiscoveredToolRoot> {
    let mut pending = vec![project.project_root.clone()];
    let mut seen_directories = HashSet::new();
    let mut seen_roots = HashSet::new();
    let mut roots = Vec::new();

    while let Some(directory) = pending.pop() {
        if ensure_not_cancelled(cancelled).is_err() {
            break;
        }
        if metrics.reached_directory_limit(directory_limit) {
            metrics.truncated = true;
            errors.push(scan_error(
                &directory,
                ScanErrorStage::ToolRoot,
                "directory-limit",
                format!("Stopped after {directory_limit} directories"),
            ));
            break;
        }
        let real_directory = match resolve_real_path(&directory) {
            Ok(path) if is_descendant_or_same(&path, &project.project_root) => path,
            Ok(path) => {
                errors.push(scan_error(
                    &directory,
                    ScanErrorStage::ToolRoot,
                    "outside-project",
                    format!("Resolved directory escapes project: {}", path.display()),
                ));
                continue;
            }
            Err(error) => {
                errors.push(scan_error(
                    &directory,
                    ScanErrorStage::ToolRoot,
                    "path-access",
                    error,
                ));
                continue;
            }
        };
        if !seen_directories.insert(normalize_path_key(&real_directory)) {
            continue;
        }
        metrics.record_directory_visit(&real_directory);
        progress(
            metrics.scanned_directories(),
            metrics.discovered_skills,
            &real_directory,
            "tool-root",
        );
        let matching = adapters
            .iter()
            .filter(|adapter| matches_adapter_root(&real_directory, adapter))
            .cloned()
            .collect::<Vec<_>>();
        if !matching.is_empty() {
            let adapter = matching
                .into_iter()
                .min_by(|left, right| left.order.cmp(&right.order).then(left.key.cmp(&right.key)))
                .expect("non-empty adapter match");
            let root_id = normalize_path_key(&real_directory);
            if seen_roots.insert(root_id.clone()) {
                metrics.discovered_roots += 1;
                roots.push(DiscoveredToolRoot {
                    root: ToolSkillRoot {
                        root_id,
                        project_id: project.project_id.clone(),
                        tool_key: adapter.key.clone(),
                        tool_name: adapter.display_name.clone(),
                        skills_root: normalize_display_path(&real_directory),
                        real_skills_root: normalize_display_path(&real_directory),
                        relative_skills_root: relative_display_path(
                            &real_directory,
                            &project.project_root,
                        )
                        .unwrap_or_default(),
                    },
                    adapter,
                    real_root: real_directory,
                    include_root_skill: false,
                });
            }
            continue;
        }
        // A project can contain a standalone Skill package without placing it
        // below a known AI-tool directory. Keep it visible in an explicit
        // unclassified group instead of silently dropping the real SKILL.md.
        if real_directory.join("SKILL.md").is_file() {
            let adapter = unclassified_adapter();
            let root_id = normalize_path_key(&real_directory);
            if seen_roots.insert(root_id.clone()) {
                metrics.discovered_roots += 1;
                roots.push(DiscoveredToolRoot {
                    root: ToolSkillRoot {
                        root_id,
                        project_id: project.project_id.clone(),
                        tool_key: adapter.key.clone(),
                        tool_name: adapter.display_name.clone(),
                        skills_root: normalize_display_path(&real_directory),
                        real_skills_root: normalize_display_path(&real_directory),
                        relative_skills_root: relative_display_path(
                            &real_directory,
                            &project.project_root,
                        )
                        .unwrap_or_default(),
                    },
                    adapter,
                    real_root: real_directory.clone(),
                    include_root_skill: true,
                });
            }
        }
        let entries = match std::fs::read_dir(&real_directory) {
            Ok(entries) => entries,
            Err(error) => {
                errors.push(scan_error(
                    &real_directory,
                    ScanErrorStage::ToolRoot,
                    "read-dir",
                    error.to_string(),
                ));
                continue;
            }
        };
        for entry in entries.flatten() {
            let Ok(metadata) = std::fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if is_link_or_reparse_point(&entry.path(), &metadata) || !metadata.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if !is_skipped_directory(&name) {
                pending.push(entry.path());
            }
        }
    }
    roots.sort_by(|left, right| {
        left.adapter
            .order
            .cmp(&right.adapter.order)
            .then(left.root.root_id.cmp(&right.root.root_id))
    });
    roots
}

fn unclassified_adapter() -> AiToolAdapter {
    AiToolAdapter {
        key: UNCLASSIFIED_TOOL_KEY.into(),
        display_name: "未分类".into(),
        project_skill_patterns: Vec::new(),
        global_skill_paths: Vec::new(),
        shared_directory: false,
        compatible_tool_keys: Vec::new(),
        recursive_skills: false,
        enabled: true,
        custom: false,
        order: 900,
    }
}

fn matches_adapter_root(path: &Path, adapter: &AiToolAdapter) -> bool {
    let components = path
        .components()
        .filter_map(|component| component.as_os_str().to_str())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>();
    adapter
        .project_skill_patterns
        .iter()
        .filter_map(|pattern| path_segments(pattern).ok())
        .any(|pattern| {
            components.len() >= pattern.len()
                && components[components.len() - pattern.len()..] == pattern
        })
}

fn scan_skill_root(
    project: &DiscoveredProject,
    root: &DiscoveredToolRoot,
    metrics: &mut ScanMetrics,
    directory_limit: usize,
    cancelled: &impl Fn() -> bool,
    progress: &mut impl FnMut(usize, usize, &Path, &str),
    errors: &mut Vec<ScanError>,
) -> Vec<ProjectSkill> {
    let mut pending = vec![root.real_root.clone()];
    let mut seen = HashSet::new();
    let mut skills = Vec::new();
    while let Some(directory) = pending.pop() {
        if ensure_not_cancelled(cancelled).is_err() {
            break;
        }
        if metrics.reached_directory_limit(directory_limit) {
            metrics.truncated = true;
            errors.push(scan_error(
                &directory,
                ScanErrorStage::Skill,
                "directory-limit",
                format!("Stopped after {directory_limit} directories"),
            ));
            break;
        }
        if metrics.discovered_skills >= MAX_SCANNED_SKILLS {
            metrics.truncated = true;
            errors.push(scan_error(
                &directory,
                ScanErrorStage::Skill,
                "skill-limit",
                format!("Stopped after {MAX_SCANNED_SKILLS} Skills"),
            ));
            break;
        }
        let real_directory = match resolve_real_path(&directory) {
            Ok(path)
                if is_descendant_or_same(&path, &root.real_root)
                    && is_descendant_or_same(&path, &project.project_root) =>
            {
                path
            }
            Ok(path) => {
                errors.push(scan_error(
                    &directory,
                    ScanErrorStage::Skill,
                    "outside-boundary",
                    format!(
                        "Skill directory escapes its registered root: {}",
                        path.display()
                    ),
                ));
                continue;
            }
            Err(error) => {
                errors.push(scan_error(
                    &directory,
                    ScanErrorStage::Skill,
                    "path-access",
                    error,
                ));
                continue;
            }
        };
        if !seen.insert(normalize_path_key(&real_directory)) {
            continue;
        }
        metrics.record_directory_visit(&real_directory);
        progress(
            metrics.scanned_directories(),
            metrics.discovered_skills,
            &real_directory,
            "skill",
        );
        let skill_file = real_directory.join("SKILL.md");
        if (root.include_root_skill || real_directory != root.real_root)
            && std::fs::symlink_metadata(&skill_file).is_ok()
        {
            match build_project_skill(project, root, &real_directory, &skill_file) {
                Ok(skill) => {
                    if let Some(parse_error) = &skill.parse_error {
                        errors.push(scan_error(
                            &skill_file,
                            ScanErrorStage::Frontmatter,
                            "parse",
                            parse_error.clone(),
                        ));
                    }
                    metrics.discovered_skills += 1;
                    skills.push(skill);
                }
                Err(error) => errors.push(scan_error(
                    &real_directory,
                    ScanErrorStage::SkillFile,
                    "invalid-skill",
                    error,
                )),
            }
        }
        let entries = match std::fs::read_dir(&real_directory) {
            Ok(entries) => entries,
            Err(error) => {
                errors.push(scan_error(
                    &real_directory,
                    ScanErrorStage::Skill,
                    "read-dir",
                    error.to_string(),
                ));
                continue;
            }
        };
        if !root.adapter.recursive_skills
            && (real_directory != root.real_root || root.include_root_skill)
        {
            continue;
        }
        for entry in entries.flatten() {
            let Ok(metadata) = std::fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if metadata.is_dir() && !is_link_or_reparse_point(&entry.path(), &metadata) {
                let name = entry.file_name().to_string_lossy().to_string();
                if !is_skipped_directory(&name) {
                    pending.push(entry.path());
                }
            }
        }
    }
    skills
}

fn build_project_skill(
    project: &DiscoveredProject,
    root: &DiscoveredToolRoot,
    skill_path: &Path,
    skill_file: &Path,
) -> Result<ProjectSkill, String> {
    let metadata = std::fs::symlink_metadata(skill_file).map_err(|error| error.to_string())?;
    if is_link_or_reparse_point(skill_file, &metadata) {
        return Err("SKILL.md must not be a symbolic link or reparse point".into());
    }
    if !metadata.is_file() {
        return Err("SKILL.md is not a regular file".into());
    }
    let real_skill_file = resolve_real_path(skill_file)?;
    if !is_descendant_or_same(&real_skill_file, skill_path) {
        return Err(format!(
            "SKILL.md resolves outside its Skill directory: {}",
            real_skill_file.display()
        ));
    }
    let folder = skill_path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .ok_or("Skill folder has no valid name")?
        .to_string();
    let parsed = parse_frontmatter(&real_skill_file);
    let display_name = parsed
        .name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| folder.clone());
    let relative_to_project = relative_display_path(skill_path, &project.project_root)?;
    let relative_to_skills_root = relative_display_path(skill_path, &root.real_root)?;
    Ok(ProjectSkill {
        skill_id: normalize_path_key(skill_path),
        workspace_type: if project.project_id == "global" {
            "global"
        } else {
            "project"
        }
        .into(),
        project_id: project.project_id.clone(),
        project_name: project.project_name.clone(),
        project_root: normalize_display_path(&project.project_root),
        tool_key: root.adapter.key.clone(),
        tool_name: root.adapter.display_name.clone(),
        compatible_tool_keys: root.adapter.compatible_tool_keys.clone(),
        root_id: root.root.root_id.clone(),
        skills_root: root.root.skills_root.clone(),
        skill_folder_name: folder,
        skill_display_name: display_name,
        skill_path: normalize_display_path(skill_path),
        real_skill_path: normalize_display_path(skill_path),
        skill_file_path: normalize_display_path(&real_skill_file),
        relative_to_project,
        relative_to_skills_root,
        description: parsed.description,
        frontmatter: parsed.value,
        valid: true,
        parse_error: parsed.parse_error,
    })
}

struct ParsedFrontmatter {
    name: Option<String>,
    description: Option<String>,
    value: Value,
    parse_error: Option<String>,
}

fn parse_frontmatter(skill_file: &Path) -> ParsedFrontmatter {
    let content = match read_frontmatter_input(skill_file) {
        Ok(content) => content,
        Err(error) => {
            return ParsedFrontmatter {
                name: None,
                description: None,
                value: Value::Object(Map::new()),
                parse_error: Some(error.to_string()),
            }
        }
    };
    let mut lines = content.lines();
    if lines.next().map(str::trim) != Some("---") {
        return ParsedFrontmatter {
            name: None,
            description: None,
            value: Value::Object(Map::new()),
            parse_error: None,
        };
    }
    let mut values = Map::new();
    let mut block_key: Option<String> = None;
    for line in lines.by_ref() {
        if line.trim() == "---" {
            return ParsedFrontmatter {
                name: values
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                description: values
                    .get("description")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                value: Value::Object(values),
                parse_error: None,
            };
        }
        if line.trim().is_empty() {
            continue;
        }
        if let Some(key) = block_key
            .as_ref()
            .filter(|_| line.chars().next().is_some_and(char::is_whitespace))
        {
            let continuation = line.trim();
            if !continuation.is_empty() {
                let existing = values.get(key).and_then(Value::as_str).unwrap_or_default();
                let joined = if existing.is_empty() {
                    continuation.to_string()
                } else {
                    format!("{existing} {continuation}")
                };
                values.insert(key.clone(), Value::String(joined));
            }
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            return ParsedFrontmatter {
                name: None,
                description: None,
                value: Value::Object(values),
                parse_error: Some("Frontmatter line must use key: value".into()),
            };
        };
        let key = key.trim();
        if key.is_empty() {
            return ParsedFrontmatter {
                name: None,
                description: None,
                value: Value::Object(values),
                parse_error: Some("Frontmatter key is empty".into()),
            };
        }
        let key = key.to_string();
        let value = value.trim().trim_matches(['\"', '\'']).to_string();
        block_key = (value.is_empty()
            || matches!(value.as_str(), ">" | ">-" | ">+" | "|" | "|-" | "|+"))
        .then(|| key.clone());
        values.insert(
            key,
            Value::String(if block_key.is_some() {
                String::new()
            } else {
                value
            }),
        );
    }
    ParsedFrontmatter {
        name: None,
        description: None,
        value: Value::Object(values),
        parse_error: Some("Frontmatter closing delimiter is missing".into()),
    }
}

fn read_frontmatter_input(skill_file: &Path) -> Result<String, String> {
    let metadata = std::fs::metadata(skill_file).map_err(|error| error.to_string())?;
    if metadata.len() > MAX_FRONTMATTER_SCAN_BYTES {
        return Err(format!(
            "SKILL.md exceeds the {} byte frontmatter scan limit",
            MAX_FRONTMATTER_SCAN_BYTES
        ));
    }
    let file = std::fs::File::open(skill_file).map_err(|error| error.to_string())?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(MAX_FRONTMATTER_SCAN_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_FRONTMATTER_SCAN_BYTES {
        return Err(format!(
            "SKILL.md exceeds the {} byte frontmatter scan limit",
            MAX_FRONTMATTER_SCAN_BYTES
        ));
    }
    String::from_utf8(bytes).map_err(|error| error.to_string())
}

fn assemble_project(
    project: DiscoveredProject,
    roots: Vec<DiscoveredToolRoot>,
    skills: Vec<ProjectSkill>,
    scan_errors: Vec<ScanError>,
) -> ProjectWorkspace {
    let mut groups = HashMap::<String, ProjectToolGroup>::new();
    for root in roots {
        let adapter = root.adapter;
        let group = groups
            .entry(adapter.key.clone())
            .or_insert_with(|| ProjectToolGroup {
                group_id: format!("{}:{}", project.project_id, adapter.key),
                project_id: project.project_id.clone(),
                tool_key: adapter.key.clone(),
                tool_name: adapter.display_name.clone(),
                tool_order: adapter.order,
                shared_directory: adapter.shared_directory,
                compatible_tool_keys: adapter.compatible_tool_keys.clone(),
                roots: Vec::new(),
                skills: Vec::new(),
                skill_count: 0,
            });
        group.roots.push(root.root);
    }
    for skill in skills {
        if let Some(group) = groups.get_mut(&skill.tool_key) {
            group.skills.push(skill);
        }
    }
    let mut tool_groups = groups
        .into_values()
        .filter_map(|mut group| {
            group.skills = deduplicate_skills(group.skills);
            group.skills.sort_by(|left, right| {
                left.skill_folder_name
                    .to_lowercase()
                    .cmp(&right.skill_folder_name.to_lowercase())
                    .then(left.skill_id.cmp(&right.skill_id))
            });
            group
                .roots
                .sort_by(|left, right| left.relative_skills_root.cmp(&right.relative_skills_root));
            group.skill_count = group.skills.len();
            (group.skill_count > 0).then_some(group)
        })
        .collect::<Vec<_>>();
    tool_groups.sort_by(|left, right| {
        left.tool_order.cmp(&right.tool_order).then(
            left.tool_name
                .to_lowercase()
                .cmp(&right.tool_name.to_lowercase()),
        )
    });
    let skill_count = tool_groups
        .iter()
        .flat_map(|group| group.skills.iter())
        .map(|skill| skill.skill_id.as_str())
        .collect::<HashSet<_>>()
        .len();
    ProjectWorkspace {
        project_id: project.project_id,
        project_name: project.project_name,
        project_root: normalize_display_path(&project.project_root),
        source_type: project.source_type,
        scan_root: project.scan_root,
        tool_groups,
        skill_count,
        scan_errors,
    }
}

fn scan_global_skill_roots(
    adapters: &[AiToolAdapter],
    metrics: &mut ScanMetrics,
    directory_limit: usize,
    cancelled: &impl Fn() -> bool,
    progress: &mut impl FnMut(usize, usize, &Path, &str),
    warnings: &mut Vec<String>,
) -> GlobalSkillWorkspace {
    let global_project = DiscoveredProject {
        project_id: "global".into(),
        project_name: "全局 Skills".into(),
        project_root: PathBuf::new(),
        source_type: WorkspaceSourceType::ManualProject,
        scan_root: None,
    };
    let mut roots = Vec::new();
    let mut errors = Vec::new();
    for adapter in adapters {
        for configured_path in &adapter.global_skill_paths {
            let path = match expand_home(configured_path).and_then(|path| resolve_real_path(&path))
            {
                Ok(path) if path.is_dir() => path,
                Ok(_) => continue,
                Err(_) => continue,
            };
            let root_id = normalize_path_key(&path);
            if roots
                .iter()
                .any(|root: &DiscoveredToolRoot| root.root.root_id == root_id)
            {
                continue;
            }
            roots.push(DiscoveredToolRoot {
                root: ToolSkillRoot {
                    root_id,
                    project_id: "global".into(),
                    tool_key: adapter.key.clone(),
                    tool_name: adapter.display_name.clone(),
                    skills_root: normalize_display_path(&path),
                    real_skills_root: normalize_display_path(&path),
                    relative_skills_root: normalize_display_path(&path),
                },
                adapter: adapter.clone(),
                real_root: path,
                include_root_skill: false,
            });
        }
    }
    let mut skills = Vec::new();
    for root in &roots {
        let pseudo_project = DiscoveredProject {
            project_root: root.real_root.clone(),
            ..global_project.clone()
        };
        skills.extend(scan_skill_root(
            &pseudo_project,
            root,
            metrics,
            directory_limit,
            cancelled,
            progress,
            &mut errors,
        ));
    }
    let mut groups = HashMap::<String, ProjectToolGroup>::new();
    for root in roots {
        let adapter = root.adapter;
        groups
            .entry(adapter.key.clone())
            .or_insert_with(|| ProjectToolGroup {
                group_id: format!("global:{}", adapter.key),
                project_id: "global".into(),
                tool_key: adapter.key.clone(),
                tool_name: adapter.display_name.clone(),
                tool_order: adapter.order,
                shared_directory: adapter.shared_directory,
                compatible_tool_keys: adapter.compatible_tool_keys.clone(),
                roots: Vec::new(),
                skills: Vec::new(),
                skill_count: 0,
            })
            .roots
            .push(root.root);
    }
    for skill in deduplicate_skills(skills) {
        if let Some(group) = groups.get_mut(&skill.tool_key) {
            group.skills.push(skill);
        }
    }
    let mut tool_groups = groups
        .into_values()
        .filter_map(|mut group| {
            group.skills = deduplicate_skills(group.skills);
            group.skills.sort_by(|left, right| {
                left.skill_folder_name
                    .to_lowercase()
                    .cmp(&right.skill_folder_name.to_lowercase())
                    .then(left.skill_id.cmp(&right.skill_id))
            });
            group
                .roots
                .sort_by(|left, right| left.relative_skills_root.cmp(&right.relative_skills_root));
            group.skill_count = group.skills.len();
            (group.skill_count > 0).then_some(group)
        })
        .collect::<Vec<_>>();
    tool_groups.sort_by_key(|group| group.tool_order);
    if !errors.is_empty() {
        warnings.extend(errors.iter().map(|error| error.message.clone()));
    }
    let skill_count = tool_groups
        .iter()
        .flat_map(|group| group.skills.iter())
        .map(|skill| skill.skill_id.as_str())
        .collect::<HashSet<_>>()
        .len();
    GlobalSkillWorkspace {
        workspace_type: "global",
        tool_groups,
        skill_count,
        scan_errors: errors,
    }
}

pub fn find_skill(snapshot: &SkillWorkspaceSnapshot, skill_id: &str) -> Option<ProjectSkill> {
    snapshot
        .projects
        .iter()
        .flat_map(|project| project.tool_groups.iter())
        .flat_map(|group| group.skills.iter())
        .chain(
            snapshot
                .global_skills
                .tool_groups
                .iter()
                .flat_map(|group| group.skills.iter()),
        )
        .find(|skill| skill.skill_id == skill_id)
        .cloned()
}

pub fn find_project_directory(
    snapshot: &SkillWorkspaceSnapshot,
    project_id: &str,
) -> Option<PathBuf> {
    snapshot
        .projects
        .iter()
        .find(|project| project.project_id == project_id)
        .map(|project| PathBuf::from(&project.project_root))
}

pub fn find_tool_root(snapshot: &SkillWorkspaceSnapshot, root_id: &str) -> Option<PathBuf> {
    snapshot
        .projects
        .iter()
        .flat_map(|project| project.tool_groups.iter())
        .chain(snapshot.global_skills.tool_groups.iter())
        .flat_map(|group| group.roots.iter())
        .find(|root| root.root_id == root_id)
        .map(|root| PathBuf::from(&root.real_skills_root))
}

fn deduplicate_skills(skills: Vec<ProjectSkill>) -> Vec<ProjectSkill> {
    let mut seen = HashSet::new();
    skills
        .into_iter()
        .filter(|skill| seen.insert(skill.skill_id.clone()))
        .collect()
}
fn is_skipped_directory(name: &str) -> bool {
    SKIPPED_DIRECTORIES
        .iter()
        .any(|skipped| name.eq_ignore_ascii_case(skipped))
}

#[cfg(windows)]
fn is_link_or_reparse_point(_path: &Path, metadata: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    metadata.file_type().is_symlink()
        || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_link_or_reparse_point(_path: &Path, metadata: &std::fs::Metadata) -> bool {
    metadata.file_type().is_symlink()
}
fn ensure_not_cancelled(cancelled: &impl Fn() -> bool) -> Result<(), String> {
    (!cancelled())
        .then_some(())
        .ok_or_else(|| "Scan cancelled".into())
}
fn scan_error(path: &Path, stage: ScanErrorStage, code: &str, message: String) -> ScanError {
    ScanError {
        path: normalize_display_path(path),
        stage,
        code: Some(code.into()),
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::{scan_workspaces, scan_workspaces_with_directory_limit};
    use crate::skills::workspace_types::{
        built_in_adapters, AiToolAdapter, WorkspaceSource, WorkspaceSourceType,
    };

    fn source(path: &std::path::Path, source_type: WorkspaceSourceType) -> WorkspaceSource {
        WorkspaceSource {
            id: uuid::Uuid::new_v4().to_string(),
            path: path.to_string_lossy().to_string(),
            source_type,
            enabled: true,
        }
    }
    fn skill(path: &std::path::Path, frontmatter: &str) {
        std::fs::create_dir_all(path).unwrap();
        std::fs::write(path.join("SKILL.md"), frontmatter).unwrap();
    }

    fn adapter(global_root: Option<&std::path::Path>) -> AiToolAdapter {
        AiToolAdapter {
            key: "test-tool".into(),
            display_name: "Test Tool".into(),
            project_skill_patterns: vec![".test/skills".into()],
            global_skill_paths: global_root
                .map(|path| vec![path.to_string_lossy().to_string()])
                .unwrap_or_default(),
            shared_directory: false,
            compatible_tool_keys: vec![],
            recursive_skills: true,
            enabled: true,
            custom: true,
            order: 1,
        }
    }

    #[cfg(windows)]
    fn create_directory_link(link: &std::path::Path, target: &std::path::Path) -> bool {
        std::process::Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                &link.to_string_lossy(),
                &target.to_string_lossy(),
            ])
            .output()
            .is_ok_and(|output| output.status.success())
    }

    #[cfg(unix)]
    fn create_directory_link(link: &std::path::Path, target: &std::path::Path) -> bool {
        std::os::unix::fs::symlink(target, link).is_ok()
    }

    #[cfg(windows)]
    fn create_file_link(link: &std::path::Path, target: &std::path::Path) -> bool {
        std::os::windows::fs::symlink_file(target, link).is_ok()
    }

    #[cfg(unix)]
    fn create_file_link(link: &std::path::Path, target: &std::path::Path) -> bool {
        std::os::unix::fs::symlink(target, link).is_ok()
    }

    #[test]
    fn scan_root_ignores_first_level_directory_links_that_escape_the_root() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-scan-root-escape-{}",
            uuid::Uuid::new_v4()
        ));
        let collection = root.join("collection");
        let outside = root.join("outside-project");
        std::fs::create_dir_all(&collection).unwrap();
        skill(&outside.join(".test/skills/escaped"), "---\n---\n");
        let link = collection.join("linked-project");
        if !create_directory_link(&link, &outside) {
            let _ = std::fs::remove_dir_all(root);
            return;
        }
        assert_eq!(
            super::resolve_real_path(&link).unwrap(),
            super::resolve_real_path(&outside).unwrap()
        );

        let snapshot = scan_workspaces(
            &[source(&collection, WorkspaceSourceType::ScanRoot)],
            &[adapter(None)],
            || false,
            |_, _, _, _| {},
        )
        .unwrap();

        assert!(snapshot.projects.is_empty());
        assert!(snapshot
            .warnings
            .iter()
            .any(|warning| warning.contains("linked workspace project")));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn skill_file_links_are_rejected_before_frontmatter_is_read() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-linked-skill-file-{}",
            uuid::Uuid::new_v4()
        ));
        let global_root = root.join("global");
        let linked_skill = global_root.join("linked");
        let outside_file = root.join("outside.md");
        std::fs::create_dir_all(&linked_skill).unwrap();
        std::fs::write(&outside_file, "---\nname: Escaped\n---\n").unwrap();
        if !create_file_link(&linked_skill.join("SKILL.md"), &outside_file) {
            let _ = std::fs::remove_dir_all(root);
            return;
        }

        let snapshot = scan_workspaces(
            &[],
            &[adapter(Some(&global_root))],
            || false,
            |_, _, _, _| {},
        )
        .unwrap();

        assert_eq!(snapshot.global_skills.skill_count, 0);
        assert!(snapshot.global_skills.scan_errors.iter().any(|error| {
            error.code.as_deref() == Some("invalid-skill")
                && error.message.contains("symbolic link or reparse point")
        }));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn oversized_skill_file_is_not_read_for_frontmatter() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-oversized-skill-{}",
            uuid::Uuid::new_v4()
        ));
        let global_root = root.join("global");
        let skill_root = global_root.join("large");
        std::fs::create_dir_all(&skill_root).unwrap();
        std::fs::write(
            skill_root.join("SKILL.md"),
            vec![b'x'; super::MAX_FRONTMATTER_SCAN_BYTES as usize + 1],
        )
        .unwrap();

        let snapshot = scan_workspaces(
            &[],
            &[adapter(Some(&global_root))],
            || false,
            |_, _, _, _| {},
        )
        .unwrap();

        assert_eq!(snapshot.global_skills.skill_count, 1);
        assert!(snapshot.global_skills.scan_errors.iter().any(|error| {
            error.code.as_deref() == Some("parse")
                && error.message.contains("frontmatter scan limit")
        }));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn skill_root_recursion_skips_known_generated_directories() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-skill-skipped-directories-{}",
            uuid::Uuid::new_v4()
        ));
        let global_root = root.join("global");
        skill(&global_root.join("visible"), "---\n---\n");
        skill(
            &global_root.join("node_modules/hidden"),
            "---\nname: Hidden\n---\n",
        );

        let snapshot = scan_workspaces(
            &[],
            &[adapter(Some(&global_root))],
            || false,
            |_, _, _, _| {},
        )
        .unwrap();

        assert_eq!(snapshot.global_skills.skill_count, 1);
        assert_eq!(
            snapshot.global_skills.tool_groups[0].skills[0].skill_folder_name,
            "visible"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn project_skill_scan_applies_directory_limit_and_marks_snapshot_incomplete() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-project-directory-limit-{}",
            uuid::Uuid::new_v4()
        ));
        let project = root.join("project");
        skill(&project.join(".test/skills/one"), "---\n---\n");

        let snapshot = scan_workspaces_with_directory_limit(
            &[source(&project, WorkspaceSourceType::ManualProject)],
            &[adapter(None)],
            4,
            || false,
            |_, _, _, _| {},
        )
        .unwrap();

        assert!(!snapshot.complete);
        assert_eq!(snapshot.scanned_directories, 3);
        assert!(snapshot.projects[0]
            .scan_errors
            .iter()
            .any(|error| error.code.as_deref() == Some("directory-limit")));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn scanned_directory_count_is_unique_across_discovery_and_skill_scan() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-unique-directory-count-{}",
            uuid::Uuid::new_v4()
        ));
        let project = root.join("project");
        skill(&project.join(".test/skills/one"), "---\n---\n");

        let snapshot = scan_workspaces(
            &[source(&project, WorkspaceSourceType::ManualProject)],
            &[adapter(None)],
            || false,
            |_, _, _, _| {},
        )
        .unwrap();

        assert_eq!(snapshot.projects[0].skill_count, 1);
        assert_eq!(snapshot.scanned_directories, 4);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn project_collection_enumeration_consumes_the_directory_limit() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-project-enumeration-limit-{}",
            uuid::Uuid::new_v4()
        ));
        let collection = root.join("collection");
        for name in ["one", "two", "three"] {
            std::fs::create_dir_all(collection.join(name)).unwrap();
        }

        let snapshot = scan_workspaces_with_directory_limit(
            &[source(&collection, WorkspaceSourceType::ScanRoot)],
            &[adapter(None)],
            2,
            || false,
            |_, _, _, _| {},
        )
        .unwrap();

        assert!(!snapshot.complete);
        assert_eq!(snapshot.scanned_directories, 2);
        assert!(snapshot
            .warnings
            .iter()
            .any(|warning| warning.contains("enumerating workspace projects")));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn global_skill_scan_applies_directory_limit_and_marks_snapshot_incomplete() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-global-directory-limit-{}",
            uuid::Uuid::new_v4()
        ));
        let global_root = root.join("global");
        skill(&global_root.join("one"), "---\n---\n");

        let snapshot = scan_workspaces_with_directory_limit(
            &[],
            &[adapter(Some(&global_root))],
            1,
            || false,
            |_, _, _, _| {},
        )
        .unwrap();

        assert!(!snapshot.complete);
        assert_eq!(snapshot.scanned_directories, 1);
        assert!(snapshot
            .global_skills
            .scan_errors
            .iter()
            .any(|error| error.code.as_deref() == Some("directory-limit")));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn global_tool_skills_scan_without_project_sources_and_stay_grouped_by_adapter() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-global-tool-skills-{}",
            uuid::Uuid::new_v4()
        ));
        let global_root = root.join(".cursor/skills");
        skill(
            &global_root.join("review"),
            "---\nname: Cursor Review\n---\n",
        );
        let adapters = [AiToolAdapter {
            key: "cursor".into(),
            display_name: "Cursor".into(),
            project_skill_patterns: vec![".cursor/skills".into()],
            global_skill_paths: vec![global_root.to_string_lossy().to_string()],
            shared_directory: false,
            compatible_tool_keys: vec![],
            recursive_skills: true,
            enabled: true,
            custom: false,
            order: 30,
        }];

        let snapshot = scan_workspaces(&[], &adapters, || false, |_, _, _, _| {}).unwrap();

        assert!(snapshot.projects.is_empty());
        assert_eq!(snapshot.global_skills.skill_count, 1);
        assert_eq!(snapshot.global_skills.tool_groups[0].tool_key, "cursor");
        assert_eq!(
            snapshot.global_skills.tool_groups[0].skills[0].skill_display_name,
            "Cursor Review"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn frontmatter_accepts_folded_multiline_values_without_hiding_real_errors() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-frontmatter-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let valid = root.join("valid.md");
        std::fs::write(
            &valid,
            "---\nname: Example\ndescription: >-\n  first line\n  second line\ntags:\n  - one\n  - two\n---\n# Body\n",
        )
        .unwrap();
        let parsed = super::parse_frontmatter(&valid);
        assert_eq!(parsed.parse_error, None);
        assert_eq!(parsed.name.as_deref(), Some("Example"));
        assert!(parsed.description.as_deref().is_some_and(|description| {
            description.contains("first line") && description.contains("second line")
        }));

        let invalid = root.join("invalid.md");
        std::fs::write(&invalid, "---\nname: Example\nnot a key value\n---\n").unwrap();
        assert!(super::parse_frontmatter(&invalid).parse_error.is_some());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn project_tree_follows_collection_first_level_then_adapter_then_skill() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-workspace-tree-{}",
            uuid::Uuid::new_v4()
        ));
        let collection = root.join("collection");
        skill(
            &collection.join("my-project/.claude/skills/writing"),
            "---\nname: Writing\ndescription: Draft\n---\n",
        );
        skill(
            &collection.join("my-project/superpower-tools/.agents/skills/brainstorming"),
            "---\n---\n",
        );
        skill(
            &collection.join("other-project/.windsurf/skills/frontend"),
            "---\n---\n",
        );
        let snapshot = scan_workspaces(
            &[source(&collection, WorkspaceSourceType::ScanRoot)],
            &built_in_adapters(),
            || false,
            |_, _, _, _| {},
        )
        .unwrap();
        let my_project = snapshot
            .projects
            .iter()
            .find(|project| project.project_name == "my-project")
            .unwrap();
        assert_eq!(my_project.skill_count, 2);
        assert_eq!(my_project.tool_groups.len(), 2);
        assert!(my_project
            .tool_groups
            .iter()
            .any(|group| group.tool_key == "agent-skills"
                && group.skills[0].skill_folder_name == "brainstorming"));
        assert!(!snapshot
            .projects
            .iter()
            .any(|project| project.project_name == "superpower-tools"
                || project.project_name == "skills"));
        let other = snapshot
            .projects
            .iter()
            .find(|project| project.project_name == "other-project")
            .unwrap();
        assert_eq!(other.tool_groups[0].tool_key, "windsurf");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn standalone_project_skills_are_kept_in_unclassified_group_without_duplicates() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-unclassified-project-skills-{}",
            uuid::Uuid::new_v4()
        ));
        let collection = root.join("collection");
        skill(
            &collection.join("project/good-talk"),
            "---\nname: Good Talk\n---\n",
        );
        skill(
            &collection.join("project/skills/review"),
            "---\nname: Review\n---\n",
        );
        skill(
            &collection.join("project/.agents/skills/known"),
            "---\nname: Known\n---\n",
        );

        let snapshot = scan_workspaces(
            &[source(&collection, WorkspaceSourceType::ScanRoot)],
            &built_in_adapters(),
            || false,
            |_, _, _, _| {},
        )
        .unwrap();
        let project = &snapshot.projects[0];
        assert_eq!(project.skill_count, 3);
        let unclassified = project
            .tool_groups
            .iter()
            .find(|group| group.tool_key == super::UNCLASSIFIED_TOOL_KEY)
            .unwrap();
        assert_eq!(unclassified.skill_count, 2);
        assert!(unclassified
            .skills
            .iter()
            .any(|item| item.skill_display_name == "Good Talk"));
        assert!(unclassified
            .skills
            .iter()
            .any(|item| item.skill_display_name == "Review"));
        assert_eq!(
            project
                .tool_groups
                .iter()
                .find(|group| group.tool_key == "agent-skills")
                .unwrap()
                .skill_count,
            1
        );
        assert!(!unclassified.skills.iter().any(|item| {
            item.skill_path
                .replace('\\', "/")
                .contains("/.agents/skills/")
        }));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn manual_project_does_not_promote_child_directories_to_projects() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-manual-project-{}",
            uuid::Uuid::new_v4()
        ));
        let project = root.join("manual-project");
        skill(&project.join("nested/.agents/skills/review"), "---\n---\n");
        let snapshot = scan_workspaces(
            &[source(&project, WorkspaceSourceType::ManualProject)],
            &built_in_adapters(),
            || false,
            |_, _, _, _| {},
        )
        .unwrap();
        assert_eq!(snapshot.projects.len(), 1);
        assert_eq!(snapshot.projects[0].project_name, "manual-project");
        assert_eq!(snapshot.projects[0].skill_count, 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn shared_agent_directory_is_not_duplicated_for_compatible_tools() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-shared-agent-{}",
            uuid::Uuid::new_v4()
        ));
        let collection = root.join("collection");
        skill(
            &collection.join("project/.agents/skills/review"),
            "---\n---\n",
        );
        let snapshot = scan_workspaces(
            &[source(&collection, WorkspaceSourceType::ScanRoot)],
            &built_in_adapters(),
            || false,
            |_, _, _, _| {},
        )
        .unwrap();
        assert_eq!(snapshot.projects[0].skill_count, 1);
        assert_eq!(snapshot.projects[0].tool_groups.len(), 1);
        assert_eq!(snapshot.projects[0].tool_groups[0].tool_key, "agent-skills");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn collection_projects_are_first_level_unique_real_directories() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-project-discovery-{}",
            uuid::Uuid::new_v4()
        ));
        let collection = root.join("collection");
        skill(
            &collection.join("project-a/nested/.claude/skills/writing"),
            "---\n---\n",
        );
        skill(
            &collection.join("project-b/.agents/skills/review"),
            "---\n---\n",
        );
        let snapshot = scan_workspaces(
            &[
                source(&collection, WorkspaceSourceType::ScanRoot),
                source(&collection, WorkspaceSourceType::ScanRoot),
            ],
            &built_in_adapters(),
            || false,
            |_, _, _, _| {},
        )
        .unwrap();
        assert_eq!(snapshot.projects.len(), 2);
        assert_eq!(
            snapshot
                .projects
                .iter()
                .map(|project| project.project_name.as_str())
                .collect::<Vec<_>>(),
            ["project-a", "project-b"]
        );
        assert!(!snapshot
            .projects
            .iter()
            .any(|project| project.project_name == "nested"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn tool_patterns_use_complete_segments_for_each_supported_project_adapter() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-tool-adapters-{}",
            uuid::Uuid::new_v4()
        ));
        let collection = root.join("collection");
        let project = collection.join("project");
        for (relative, name) in [
            (".claude/skills", "claude"),
            (".agents/skills", "agents"),
            (".github/skills", "copilot"),
            ("nested/.windsurf/skills", "windsurf"),
            ("nested/.qoder/skills", "qoder"),
            ("nested/.codebuddy/skills", "codebuddy"),
        ] {
            skill(&project.join(relative).join(name), "---\n---\n");
        }
        std::fs::create_dir_all(project.join("nested/my-skills-backup/not-a-skill")).unwrap();
        std::fs::write(
            project.join("nested/my-skills-backup/not-a-skill/SKILL.md"),
            "---\n---\n",
        )
        .unwrap();
        let snapshot = scan_workspaces(
            &[source(&collection, WorkspaceSourceType::ScanRoot)],
            &built_in_adapters(),
            || false,
            |_, _, _, _| {},
        )
        .unwrap();
        let workspace = &snapshot.projects[0];
        assert_eq!(workspace.project_name, "project");
        assert_eq!(workspace.skill_count, 7);
        assert_eq!(
            workspace
                .tool_groups
                .iter()
                .map(|group| group.tool_key.as_str())
                .collect::<Vec<_>>(),
            [
                "claude-code",
                "agent-skills",
                "github-copilot",
                "windsurf",
                "qoder",
                "codebuddy",
                super::UNCLASSIFIED_TOOL_KEY
            ]
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn disabled_adapter_is_excluded_and_custom_adapter_participates_without_engine_changes() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-custom-adapter-{}",
            uuid::Uuid::new_v4()
        ));
        let collection = root.join("collection");
        skill(
            &collection.join("project/.claude/skills/writing"),
            "---\n---\n",
        );
        skill(
            &collection.join("project/.custom-ai/skills/custom"),
            "---\n---\n",
        );
        let mut adapters = built_in_adapters();
        adapters
            .iter_mut()
            .find(|adapter| adapter.key == "claude-code")
            .unwrap()
            .enabled = false;
        adapters.push(AiToolAdapter {
            key: "custom".into(),
            display_name: "Custom".into(),
            project_skill_patterns: vec![".custom-ai/skills".into()],
            global_skill_paths: vec![],
            shared_directory: false,
            compatible_tool_keys: vec![],
            recursive_skills: true,
            enabled: true,
            custom: true,
            order: 999,
        });
        let snapshot = scan_workspaces(
            &[source(&collection, WorkspaceSourceType::ScanRoot)],
            &adapters,
            || false,
            |_, _, _, _| {},
        )
        .unwrap();
        assert_eq!(snapshot.projects[0].skill_count, 2);
        assert!(snapshot.projects[0]
            .tool_groups
            .iter()
            .any(|group| group.tool_key == "custom" && group.skill_count == 1));
        assert!(snapshot.projects[0]
            .tool_groups
            .iter()
            .any(|group| group.tool_key == super::UNCLASSIFIED_TOOL_KEY && group.skill_count == 1));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn nested_skill_directories_parse_frontmatter_and_fall_back_on_errors() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-nested-skills-{}",
            uuid::Uuid::new_v4()
        ));
        let collection = root.join("collection");
        skill(
            &collection.join("project/.codebuddy/skills/document/pdf"),
            "---\nname: PDF Helper\ndescription: Documents\n---\n",
        );
        skill(
            &collection.join("project/.codebuddy/skills/code/review"),
            "---\nnot valid\n---\n",
        );
        std::fs::create_dir_all(collection.join("project/.codebuddy/skills/document/no-skill"))
            .unwrap();
        let snapshot = scan_workspaces(
            &[source(&collection, WorkspaceSourceType::ScanRoot)],
            &built_in_adapters(),
            || false,
            |_, _, _, _| {},
        )
        .unwrap();
        let skills = &snapshot.projects[0].tool_groups[0].skills;
        assert_eq!(skills.len(), 2);
        assert!(skills
            .iter()
            .any(|item| item.relative_to_skills_root == "document/pdf"
                && item.skill_display_name == "PDF Helper"));
        assert!(skills
            .iter()
            .any(|item| item.relative_to_skills_root == "code/review"
                && item.skill_display_name == "review"
                && item.parse_error.is_some()));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn same_name_different_paths_are_kept_and_multiple_roots_remain_attached_to_one_tool_group() {
        let root = std::env::temp_dir().join(format!(
            "agent-toolbox-multiple-roots-{}",
            uuid::Uuid::new_v4()
        ));
        let collection = root.join("collection");
        skill(
            &collection.join("project/.agents/skills/writing"),
            "---\n---\n",
        );
        skill(
            &collection.join("project/packages/web/.agents/skills/writing"),
            "---\n---\n",
        );
        let snapshot = scan_workspaces(
            &[source(&collection, WorkspaceSourceType::ScanRoot)],
            &built_in_adapters(),
            || false,
            |_, _, _, _| {},
        )
        .unwrap();
        let group = &snapshot.projects[0].tool_groups[0];
        assert_eq!(group.tool_key, "agent-skills");
        assert_eq!(group.roots.len(), 2);
        assert_eq!(group.skill_count, 2);
        assert_ne!(group.skills[0].skill_id, group.skills[1].skill_id);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn each_scan_replaces_deleted_skill_results() {
        let root =
            std::env::temp_dir().join(format!("agent-toolbox-refresh-{}", uuid::Uuid::new_v4()));
        let collection = root.join("collection");
        let skill_path = collection.join("project/.agents/skills/temporary");
        skill(&skill_path, "---\n---\n");
        let sources = [source(&collection, WorkspaceSourceType::ScanRoot)];
        let before =
            scan_workspaces(&sources, &built_in_adapters(), || false, |_, _, _, _| {}).unwrap();
        std::fs::remove_dir_all(&skill_path).unwrap();
        let after =
            scan_workspaces(&sources, &built_in_adapters(), || false, |_, _, _, _| {}).unwrap();
        assert_eq!(before.projects[0].skill_count, 1);
        assert_eq!(after.projects[0].skill_count, 0);
        assert!(after.projects[0].tool_groups.is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn projects_with_the_same_name_stay_distinct_when_their_real_roots_differ() {
        let root =
            std::env::temp_dir().join(format!("agent-toolbox-same-name-{}", uuid::Uuid::new_v4()));
        let first = root.join("first");
        let second = root.join("second");
        skill(&first.join("project/.claude/skills/writing"), "---\n---\n");
        skill(&second.join("project/.agents/skills/writing"), "---\n---\n");
        let snapshot = scan_workspaces(
            &[
                source(&first, WorkspaceSourceType::ScanRoot),
                source(&second, WorkspaceSourceType::ScanRoot),
            ],
            &built_in_adapters(),
            || false,
            |_, _, _, _| {},
        )
        .unwrap();
        assert_eq!(snapshot.projects.len(), 2);
        assert_eq!(
            snapshot
                .projects
                .iter()
                .filter(|project| project.project_name == "project")
                .count(),
            2
        );
        assert_ne!(
            snapshot.projects[0].project_id,
            snapshot.projects[1].project_id
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
