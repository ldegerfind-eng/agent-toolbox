use std::fs;
use std::io::Read;
use std::path::Path;

use base64::Engine;

use crate::db::SqliteDbState;

use super::store;
use super::types::{
    ArtifactCategory, ArtifactPreview, ArtifactPreviewUnavailableReason, ArtifactStatus,
};

pub const MAX_PREVIEW_BYTES: u64 = 10 * 1024 * 1024;

pub fn is_raster_image_extension(extension: &str) -> bool {
    matches!(
        extension
            .trim_start_matches('.')
            .to_ascii_lowercase()
            .as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif"
    )
}

pub fn validate_raster_image(path: &Path, extension: &str) -> Result<(), String> {
    let mut file = fs::File::open(path)
        .map_err(|error| format!("Unable to read the image signature: {}", error.kind()))?;
    let mut signature = [0_u8; 12];
    let bytes_read = file
        .read(&mut signature)
        .map_err(|error| format!("Unable to read the image signature: {}", error.kind()))?;
    image_mime_type(extension, &signature[..bytes_read])
        .map(|_| ())
        .map_err(preview_unavailable_message)
}

pub fn image_mime_type(
    extension: &str,
    bytes: &[u8],
) -> Result<&'static str, ArtifactPreviewUnavailableReason> {
    let extension = extension.trim_start_matches('.').to_ascii_lowercase();
    let mime_type = match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => return Err(ArtifactPreviewUnavailableReason::UnsupportedFormat),
    };
    let signature_matches = match extension.as_str() {
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => bytes.starts_with(&[0xff, 0xd8, 0xff]),
        "webp" => bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        "gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        _ => false,
    };
    if !signature_matches {
        return Err(ArtifactPreviewUnavailableReason::ContentMismatch);
    }
    Ok(mime_type)
}

fn preview_unavailable_message(reason: ArtifactPreviewUnavailableReason) -> String {
    match reason {
        ArtifactPreviewUnavailableReason::UnsupportedFormat => {
            "This image type is not allowed for inline preview"
        }
        ArtifactPreviewUnavailableReason::ContentMismatch => {
            "The image contents do not match its file extension"
        }
        _ => "The image cannot be previewed",
    }
    .into()
}

pub fn get_artifact_preview(
    state: &SqliteDbState,
    artifact_id: &str,
) -> Result<ArtifactPreview, String> {
    let artifact = store::refresh_artifact_health(state, vec![artifact_id.to_string()])?
        .into_iter()
        .next()
        .ok_or_else(|| "Artifact record not found".to_string())?;
    let unavailable = |reason| ArtifactPreview::Unavailable {
        artifact_id: artifact.id.clone(),
        reason,
    };
    let status_reason = match artifact.status {
        ArtifactStatus::Healthy => None,
        ArtifactStatus::Missing => Some(ArtifactPreviewUnavailableReason::Missing),
        ArtifactStatus::Inaccessible => Some(ArtifactPreviewUnavailableReason::Inaccessible),
        ArtifactStatus::TypeChanged => Some(ArtifactPreviewUnavailableReason::TypeChanged),
    };
    if let Some(reason) = status_reason {
        return Ok(unavailable(reason));
    }
    if artifact.category != ArtifactCategory::Image {
        return Ok(unavailable(ArtifactPreviewUnavailableReason::NotImage));
    }
    let path = Path::new(&artifact.path);
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(unavailable(ArtifactPreviewUnavailableReason::Missing));
        }
        Err(_) => return Ok(unavailable(ArtifactPreviewUnavailableReason::ReadFailed)),
    };
    if metadata.len() > MAX_PREVIEW_BYTES {
        return Ok(unavailable(ArtifactPreviewUnavailableReason::TooLarge));
    }
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(unavailable(ArtifactPreviewUnavailableReason::Missing));
        }
        Err(_) => return Ok(unavailable(ArtifactPreviewUnavailableReason::ReadFailed)),
    };
    if bytes.len() as u64 > MAX_PREVIEW_BYTES {
        return Ok(unavailable(ArtifactPreviewUnavailableReason::TooLarge));
    }
    let mime_type = match image_mime_type(&artifact.extension, &bytes) {
        Ok(mime_type) => mime_type,
        Err(reason) => return Ok(unavailable(reason)),
    };
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(ArtifactPreview::Ready {
        artifact_id: artifact.id,
        mime_type: mime_type.into(),
        data_url: format!("data:{mime_type};base64,{encoded}"),
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use chrono::Utc;
    use uuid::Uuid;

    use super::*;
    use crate::artifacts::store::{
        adopt_candidates, insert_artifact, new_artifact, save_artifact_preferences, NewArtifact,
    };
    use crate::artifacts::types::{
        AdoptArtifactCandidatesRequest, ArtifactCandidate, ArtifactCategory, ArtifactScanRootInput,
    };

    #[test]
    fn preview_accepts_raster_image_id_and_rejects_non_images() {
        let temp = std::env::temp_dir().join(format!("artifact-preview-{}", Uuid::new_v4()));
        let root = temp.join("root");
        fs::create_dir_all(&root).unwrap();
        let image = root.join("image.png");
        let document = root.join("document.md");
        fs::write(&image, b"\x89PNG\r\n\x1a\n").unwrap();
        fs::write(&document, b"document").unwrap();
        let state = SqliteDbState::new(&temp).unwrap();
        save_artifact_preferences(
            &state,
            vec![ArtifactScanRootInput {
                id: Some("root-1".into()),
                path: root.to_string_lossy().to_string(),
                source: "Codex".into(),
                enabled: true,
                categories: vec![ArtifactCategory::Image, ArtifactCategory::Document],
                project_id: None,
            }],
        )
        .unwrap();
        let candidate = |path: &Path, category, extension: &str| ArtifactCandidate {
            scan_root_id: "root-1".into(),
            name: path.file_name().unwrap().to_string_lossy().to_string(),
            path: path.to_string_lossy().to_string(),
            extension: extension.into(),
            category,
            source: "untrusted".into(),
            size_bytes: 0,
            modified_at: Utc::now().to_rfc3339(),
            already_exists: false,
            duplicate: false,
            adoptable: true,
            warning: None,
        };
        let adopted = adopt_candidates(
            &state,
            AdoptArtifactCandidatesRequest {
                candidates: vec![
                    candidate(&image, ArtifactCategory::Image, ".png"),
                    candidate(&document, ArtifactCategory::Document, ".md"),
                ],
                selected_indices: vec![0, 1],
            },
        )
        .unwrap();
        let preview = get_artifact_preview(&state, &adopted[0].id).unwrap();
        assert!(matches!(
            preview,
            ArtifactPreview::Ready { data_url, .. } if data_url.starts_with("data:image/png;base64,")
        ));
        assert!(matches!(
            get_artifact_preview(&state, &adopted[1].id).unwrap(),
            ArtifactPreview::Unavailable {
                reason: ArtifactPreviewUnavailableReason::NotImage,
                ..
            }
        ));
        fs::remove_file(image).unwrap();
        assert!(matches!(
            get_artifact_preview(&state, &adopted[0].id).unwrap(),
            ArtifactPreview::Unavailable {
                reason: ArtifactPreviewUnavailableReason::Missing,
                ..
            }
        ));
        let _ = fs::remove_dir_all(temp);
    }

    #[test]
    fn preview_validates_allowed_signatures_and_rejects_spoofed_images() {
        assert_eq!(
            image_mime_type(".png", b"\x89PNG\r\n\x1a\n"),
            Ok("image/png")
        );
        assert_eq!(
            image_mime_type(".jpg", &[0xff, 0xd8, 0xff]),
            Ok("image/jpeg")
        );
        assert_eq!(
            image_mime_type(".webp", b"RIFF\0\0\0\0WEBP"),
            Ok("image/webp")
        );
        assert_eq!(image_mime_type(".gif", b"GIF89a"), Ok("image/gif"));
        assert_eq!(
            image_mime_type(".png", b"synthetic image fixture"),
            Err(ArtifactPreviewUnavailableReason::ContentMismatch),
        );
    }

    #[test]
    fn preview_rejects_oversized_svg_and_out_of_root_images() {
        let temp = std::env::temp_dir().join(format!("artifact-preview-limits-{}", Uuid::new_v4()));
        let root = temp.join("root");
        fs::create_dir_all(&root).unwrap();
        let oversized = root.join("oversized.png");
        fs::File::create(&oversized)
            .unwrap()
            .set_len(MAX_PREVIEW_BYTES + 1)
            .unwrap();
        let svg = root.join("vector.svg");
        fs::write(&svg, b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
        let outside = temp.join("outside.png");
        fs::write(&outside, b"\x89PNG\r\n").unwrap();
        let state = SqliteDbState::new(&temp).unwrap();
        save_artifact_preferences(
            &state,
            vec![ArtifactScanRootInput {
                id: Some("root-1".into()),
                path: root.to_string_lossy().to_string(),
                source: "Codex".into(),
                enabled: true,
                categories: vec![ArtifactCategory::Image],
                project_id: None,
            }],
        )
        .unwrap();
        let candidate = |path: &Path| ArtifactCandidate {
            scan_root_id: "root-1".into(),
            name: path.file_name().unwrap().to_string_lossy().to_string(),
            path: path.to_string_lossy().to_string(),
            extension: path
                .extension()
                .map(|extension| format!(".{}", extension.to_string_lossy()))
                .unwrap(),
            category: ArtifactCategory::Image,
            source: "untrusted".into(),
            size_bytes: 0,
            modified_at: Utc::now().to_rfc3339(),
            already_exists: false,
            duplicate: false,
            adoptable: true,
            warning: None,
        };
        let adopted = adopt_candidates(
            &state,
            AdoptArtifactCandidatesRequest {
                candidates: vec![candidate(&oversized), candidate(&svg)],
                selected_indices: vec![0, 1],
            },
        )
        .unwrap();

        assert!(matches!(
            get_artifact_preview(&state, &adopted[0].id).unwrap(),
            ArtifactPreview::Unavailable {
                reason: ArtifactPreviewUnavailableReason::TooLarge,
                ..
            }
        ));
        assert!(matches!(
            get_artifact_preview(&state, &adopted[1].id).unwrap(),
            ArtifactPreview::Unavailable {
                reason: ArtifactPreviewUnavailableReason::UnsupportedFormat,
                ..
            }
        ));

        let forged = new_artifact(NewArtifact {
            name: "outside.png".into(),
            path: outside.to_string_lossy().to_string(),
            extension: ".png".into(),
            category: ArtifactCategory::Image,
            source: "Codex".into(),
            source_root_id: "root-1".into(),
            size_bytes: 6,
            modified_at: Utc::now().to_rfc3339(),
        });
        insert_artifact(&state.conn.lock().unwrap(), &forged).unwrap();
        assert!(matches!(
            get_artifact_preview(&state, &forged.id).unwrap(),
            ArtifactPreview::Unavailable {
                reason: ArtifactPreviewUnavailableReason::Inaccessible,
                ..
            }
        ));

        let _ = fs::remove_dir_all(temp);
    }
}
