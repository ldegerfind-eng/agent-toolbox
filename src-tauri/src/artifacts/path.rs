use std::path::{Path, PathBuf};

pub fn canonicalize_existing(path: &Path) -> Result<PathBuf, String> {
    std::fs::canonicalize(path)
        .map(strip_verbatim_prefix)
        .map_err(|error| format!("Unable to resolve the selected path: {}", error.kind()))
}

pub fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let value = path.to_string_lossy();
        if let Some(rest) = value.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = value.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path
}

pub fn path_identity(path: &Path) -> String {
    let value = strip_verbatim_prefix(path.to_path_buf())
        .to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .to_string();
    #[cfg(windows)]
    {
        value.to_lowercase()
    }
    #[cfg(not(windows))]
    {
        value
    }
}

pub fn is_within_root(path: &Path, root: &Path) -> bool {
    let path = path_identity(path);
    let root = path_identity(root);
    if path == root {
        return false;
    }
    let separator = if root.contains('\\') { '\\' } else { '/' };
    path.starts_with(&format!("{root}{separator}"))
}

#[cfg(test)]
mod tests {
    use super::{is_within_root, path_identity};
    use std::path::Path;

    #[test]
    fn descendant_check_rejects_sibling_prefixes_and_root_itself() {
        let root = Path::new("C:\\workspace\\artifacts");
        assert!(is_within_root(
            Path::new("C:\\workspace\\artifacts\\image.png"),
            root
        ));
        assert!(!is_within_root(root, root));
        assert!(!is_within_root(
            Path::new("C:\\workspace\\artifacts-other\\image.png"),
            root
        ));
    }

    #[test]
    fn identity_trims_trailing_separators() {
        assert_eq!(
            path_identity(Path::new("C:\\workspace\\artifacts\\")),
            path_identity(Path::new("C:\\workspace\\artifacts"))
        );
    }
}
