use std::path::{Component, Path, PathBuf};

pub fn normalize_absolute_path(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute() {
        return Err(format!("Path must be absolute: {}", path.display()));
    }

    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    return Err(format!("Path escapes its root: {}", path.display()));
                }
            }
            _ => normalized.push(component.as_os_str()),
        }
    }
    Ok(normalized)
}

#[cfg(windows)]
fn strip_windows_verbatim_prefix(path: PathBuf) -> PathBuf {
    let value = path.to_string_lossy();
    if let Some(rest) = value.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = value.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path
    }
}

#[cfg(not(windows))]
fn strip_windows_verbatim_prefix(path: PathBuf) -> PathBuf {
    path
}

pub fn resolve_real_path(path: &Path) -> Result<PathBuf, String> {
    let normalized = normalize_absolute_path(path)?;
    let real = std::fs::canonicalize(&normalized)
        .map_err(|error| format!("Cannot resolve {}: {error}", normalized.display()))?;
    normalize_absolute_path(&strip_windows_verbatim_prefix(real))
}

pub fn resolve_existing_ancestors(path: &Path) -> Result<PathBuf, String> {
    let normalized = normalize_absolute_path(path)?;
    let mut existing = normalized.clone();
    let mut missing = Vec::new();
    while !existing.exists() {
        let component = existing
            .file_name()
            .ok_or_else(|| format!("Cannot resolve path safely: {}", path.display()))?
            .to_os_string();
        missing.push(component);
        if !existing.pop() {
            return Err(format!("Cannot resolve path safely: {}", path.display()));
        }
    }
    let mut real = resolve_real_path(&existing)?;
    for component in missing.into_iter().rev() {
        real.push(component);
    }
    normalize_absolute_path(&real)
}

pub fn normalize_display_path(path: &Path) -> String {
    strip_windows_verbatim_prefix(path.to_path_buf())
        .to_string_lossy()
        .trim_end_matches(['/', '\\'])
        .to_string()
}

pub fn normalize_path_key(path: &Path) -> String {
    let display = normalize_display_path(path);
    if cfg!(windows) {
        display.to_lowercase()
    } else {
        display
    }
}

fn path_boundary_key(path: &Path) -> String {
    normalize_path_key(path).replace('\\', "/")
}

pub fn is_descendant_or_same(path: &Path, root: &Path) -> bool {
    let path = path_boundary_key(path);
    let root = path_boundary_key(root);
    path == root || path.starts_with(&format!("{root}/"))
}

#[cfg(test)]
pub fn is_strict_descendant(path: &Path, root: &Path) -> bool {
    path_boundary_key(path).starts_with(&format!("{}/", path_boundary_key(root)))
}

pub fn relative_display_path(path: &Path, root: &Path) -> Result<String, String> {
    path.strip_prefix(root)
        .map(|relative| relative.to_string_lossy().replace('\\', "/"))
        .map_err(|_| format!("{} is outside {}", path.display(), root.display()))
}

pub fn expand_home(path: &str) -> Result<PathBuf, String> {
    let trimmed = path.trim();
    let expanded = if trimmed == "~" || trimmed.starts_with("~/") || trimmed.starts_with("~\\") {
        let home = std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .map_err(|_| "Cannot resolve the current user's home directory".to_string())?;
        format!("{}{}", home.trim_end_matches(['/', '\\']), &trimmed[1..])
    } else {
        trimmed.to_string()
    };
    normalize_absolute_path(Path::new(&expanded))
}

pub fn is_safe_open_target(path: &Path) -> bool {
    let sensitive_roots = [
        "windows",
        "program files",
        "program files (x86)",
        "programdata",
        "system volume information",
        "$recycle.bin",
    ];
    let first_directory = path
        .components()
        .filter_map(|component| match component {
            Component::Normal(value) => value.to_str(),
            _ => None,
        })
        .next()
        .map(str::to_ascii_lowercase);

    path.is_absolute()
        && path.parent().is_some()
        && path.components().count() > 1
        && !matches!(
            path.components().next_back(),
            Some(Component::RootDir | Component::Prefix(_))
        )
        && !first_directory.is_some_and(|directory| sensitive_roots.contains(&directory.as_str()))
}

pub fn path_segments(path: &str) -> Result<Vec<String>, String> {
    let normalized = path.trim().replace('\\', "/");
    if normalized.is_empty()
        || normalized.starts_with('/')
        || normalized
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(format!("Skill path pattern is invalid: {path}"));
    }
    Ok(normalized
        .split('/')
        .map(|part| part.to_ascii_lowercase())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::{is_descendant_or_same, is_strict_descendant, path_segments};
    use std::path::Path;

    #[test]
    fn path_patterns_require_complete_non_relative_segments() {
        assert_eq!(
            path_segments(".agents/skills").unwrap(),
            [".agents", "skills"]
        );
        assert!(path_segments("../skills").is_err());
        assert!(path_segments("my-skills-backup").is_ok());
    }

    #[test]
    fn descendants_do_not_match_path_prefixes() {
        let root = Path::new("C:/workspace/project");
        assert!(is_descendant_or_same(
            Path::new("C:/workspace/project"),
            root
        ));
        assert!(is_strict_descendant(
            Path::new("C:/workspace/project/skills"),
            root
        ));
        assert!(!is_descendant_or_same(
            Path::new("C:/workspace/project-other"),
            root
        ));
    }
}
