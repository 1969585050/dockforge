use std::path::Path;

use dockforge_core::{DockForgeError, ImageInfo, Result};

use futures_util::{Stream, StreamExt};
use tokio::io::{AsyncWriteExt, BufWriter};

// 以容器实际使用的镜像 ID 为准，避免同名标签更新后误打包新版。
pub(super) fn image_refs<'a>(ids: &[String], images: &'a [ImageInfo]) -> Result<Vec<&'a str>> {
    if ids.is_empty() {
        return Err(DockForgeError::InvalidInput("请选择要打包的镜像".into()));
    }
    let mut seen = std::collections::HashSet::new();
    let mut refs = Vec::new();
    for id in ids {
        if !seen.insert(id) {
            continue;
        }
        let image = images
            .iter()
            .find(|img| &img.id == id)
            .ok_or_else(|| DockForgeError::NotFound("本地镜像已变更，请刷新后重试".into()))?;
        let before = refs.len();
        refs.extend(
            image
                .repo_tags
                .iter()
                .filter(|tag| !tag.is_empty() && !tag.starts_with("<none>"))
                .map(String::as_str),
        );
        if refs.len() == before {
            refs.push(image.id.as_str());
        }
    }
    Ok(refs)
}

pub(super) async fn write_archive<B: AsRef<[u8]>, E: std::fmt::Display>(
    path: &Path,
    mut stream: impl Stream<Item = std::result::Result<B, E>> + Unpin,
    mut progress: impl FnMut(u64),
) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| DockForgeError::InvalidInput("请选择保存目录".into()))?;
    let (file, temp) = tempfile::NamedTempFile::new_in(parent)?.into_parts();
    let mut writer = BufWriter::with_capacity(256 * 1024, tokio::fs::File::from_std(file));
    let mut bytes = 0u64;
    let mut reported = 0;
    let mut padding = 0;
    while let Some(result) = stream.next().await {
        let chunk = result.map_err(|e| DockForgeError::Docker(format!("镜像打包失败: {e}")))?;
        let data = chunk.as_ref();
        writer.write_all(data).await?;
        bytes += data.len() as u64;
        let zeros = data
            .iter()
            .rev()
            .take(1024)
            .take_while(|&&b| b == 0)
            .count();
        padding = if zeros == data.len() {
            padding + zeros
        } else {
            zeros
        };
        if bytes - reported >= 4 * 1024 * 1024 {
            progress(bytes);
            reported = bytes;
        }
    }
    // Docker 输出为 tar。缺少结尾的两个空块时保留原文件。
    if bytes < 1536 || bytes % 512 != 0 || padding < 1024 {
        return Err(DockForgeError::Docker("镜像归档不完整，请重新下载".into()));
    }
    writer.flush().await?;
    writer.get_ref().sync_all().await?;
    drop(writer);
    temp.persist(path).map_err(|e| e.error)?;
    progress(bytes);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::stream;

    fn image(id: &str, tags: &[&str]) -> ImageInfo {
        ImageInfo {
            id: id.into(),
            short_id: id.into(),
            repo_tags: tags.iter().map(|s| s.to_string()).collect(),
            created: 0,
            size: 0,
            containers: 0,
        }
    }

    #[test]
    fn save_matches_image_ids_preserves_tags_and_deduplicates_replicas() {
        let images = [
            image("a", &["repo:1", "repo:latest"]),
            image("b", &["<none>:<none>"]),
        ];
        assert_eq!(
            image_refs(&["a".into(), "a".into(), "b".into()], &images).unwrap(),
            ["repo:1", "repo:latest", "b"]
        );
        assert!(image_refs(&[], &images).is_err());
        assert!(image_refs(&["gone".into()], &images).is_err());
    }

    #[tokio::test]
    async fn incomplete_download_never_replaces_existing_archive() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("demo.tar");
        std::fs::write(&path, b"original").unwrap();
        let broken = stream::iter([Ok(vec![1; 1024]), Err("disconnected")]);
        assert!(write_archive(&path, broken, |_| {}).await.is_err());
        let short = stream::iter([Ok::<_, &str>(vec![1; 1024])]);
        assert!(write_archive(&path, short, |_| {}).await.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 1);
        let valid = stream::iter([Ok::<_, &str>(vec![1; 512]), Ok(vec![0; 1024])]);
        let mut written = 0;
        write_archive(&path, valid, |n| written = n).await.unwrap();
        assert_eq!(written, 1536);
        assert_eq!(std::fs::metadata(&path).unwrap().len(), written);
    }

    #[tokio::test]
    #[ignore = "requires a local Docker engine with tagged images and tar"]
    async fn live_export_contains_selected_tags_and_docker_manifest() {
        let engine = crate::DockerEngine::connect_local().unwrap();
        let available = engine.list_images().await.unwrap();
        let mut tagged: Vec<_> = available
            .iter()
            .filter(|img| img.repo_tags.iter().any(|s| !s.starts_with("<none>")))
            .collect();
        tagged.sort_by_key(|img| img.size);
        let ids: Vec<_> = tagged.iter().take(2).map(|img| img.id.clone()).collect();
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("images.tar");
        engine.export_images(&ids, &path, |_| {}).await.unwrap();
        let manifest = std::process::Command::new("tar")
            .arg("-xOf")
            .arg(&path)
            .arg("manifest.json")
            .output()
            .unwrap();
        assert!(manifest.status.success());
        let entries: Vec<serde_json::Value> = serde_json::from_slice(&manifest.stdout).unwrap();
        for img in tagged.iter().take(2) {
            assert!(entries.iter().any(|entry| entry["RepoTags"]
                .as_array()
                .is_some_and(|tags| tags
                    .iter()
                    .any(|tag| img.repo_tags.iter().any(|expected| tag == expected)))));
        }
    }
}
