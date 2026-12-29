use std::path::Path;

use dockforge_core::{DockForgeError, ImageInfo, Result};

use futures_util::{Stream, StreamExt};
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio_util::io::ReaderStream;

async fn open_archive(path: &Path) -> Result<tokio::fs::File> {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if !path.is_absolute()
        || ![
            ".tar",
            ".tar.gz",
            ".tgz",
            ".tar.bz2",
            ".tar.xz",
            ".tar.zst",
            ".tar.zstd",
        ]
        .iter()
        .any(|suffix| name.ends_with(suffix))
    {
        return Err(DockForgeError::InvalidInput(
            "请选择 Docker 镜像归档文件".into(),
        ));
    }
    let metadata = tokio::fs::metadata(path).await?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err(DockForgeError::InvalidInput(
            "镜像归档必须是非空文件".into(),
        ));
    }
    Ok(tokio::fs::File::open(path).await?)
}

pub(super) async fn load_archive(
    docker: &bollard::Docker,
    path: &Path,
    mut progress: impl FnMut(u64) + Send + 'static,
) -> Result<()> {
    let file = open_archive(path).await?;
    let size = file.metadata().await?.len();
    let mut bytes = 0u64;
    let mut reported = 0;
    // Bollard 接受字节流，单独保留本地读错误，避免被 Docker 的归档截断提示覆盖。
    let (failure, mut failed) = tokio::sync::mpsc::channel(1);
    let input = ReaderStream::with_capacity(file, 256 * 1024).scan((), move |_, block| {
        std::future::ready(match block {
            Ok(data) => {
                bytes += data.len() as u64;
                if bytes - reported >= 4 * 1024 * 1024 || bytes == size {
                    progress(bytes);
                    reported = bytes;
                }
                Some(data)
            }
            Err(err) => {
                let _ = failure.try_send(err);
                None
            }
        })
    });
    let client = docker
        .clone()
        .with_timeout(std::time::Duration::from_secs(3600));
    let mut events = client.import_image_stream(
        bollard::image::ImportImageOptions { quiet: true },
        input,
        None,
    );
    let mut received = false;
    while let Some(event) = events.next().await {
        if let Ok(err) = failed.try_recv() {
            return Err(err.into());
        }
        let event = event.map_err(|e| DockForgeError::Docker(format!("加载镜像失败: {e}")))?;
        if let Some(error) = event.error_detail.and_then(|detail| detail.message) {
            return Err(DockForgeError::Docker(error));
        }
        received |= event.stream.is_some();
    }
    if !received {
        return Err(DockForgeError::Docker(
            "Docker 未返回镜像加载结果，请刷新检查".into(),
        ));
    }
    Ok(())
}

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
    if bytes < 1536 || !bytes.is_multiple_of(512) || padding < 1024 {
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

    #[tokio::test]
    async fn rejects_non_archives_before_contacting_docker() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("empty.tar");
        std::fs::write(&path, []).unwrap();
        assert!(open_archive(&path).await.is_err());
        let dir = temp.path().join("directory.tar");
        std::fs::create_dir(&dir).unwrap();
        assert!(open_archive(&dir).await.is_err());
        let text = temp.path().join("compose.yaml");
        std::fs::write(&text, b"services:").unwrap();
        assert!(open_archive(&text).await.is_err());
        assert!(open_archive(Path::new("relative.tar")).await.is_err());
    }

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
