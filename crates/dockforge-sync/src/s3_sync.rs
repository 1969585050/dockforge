use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use dockforge_core::library::is_sensitive_filename;
use dockforge_core::{DockForgeError, Result, SecretStore, SyncConfig, SyncStatus};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HOST};
use reqwest::{Client, Method, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

use crate::secrets::SECRET_SERVICE_NAME;

const MANIFEST_FILENAME: &str = ".dockforge-manifest.json";
const EMPTY_PAYLOAD_SHA256: &str =
    "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

pub fn s3_secret_account_key(endpoint: &str, bucket: &str) -> String {
    format!(
        "s3::{}/{}",
        endpoint.trim().trim_end_matches('/'),
        bucket.trim()
    )
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct ManifestEntry {
    sha256: String,
    size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SyncManifest {
    version: u32,
    updated_at: String,
    message: String,
    files: BTreeMap<String, ManifestEntry>,
}

#[derive(Debug, Clone)]
struct LocalFileRecord {
    abs_path: PathBuf,
    sha256: String,
    size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ListObjectsPage {
    keys: Vec<String>,
    is_truncated: bool,
    next_continuation_token: Option<String>,
}

#[derive(Debug, Clone)]
struct S3ResolvedConfig {
    endpoint: Url,
    region: String,
    bucket: String,
    prefix: String,
    access_key: String,
    secret_key: String,
    force_path_style: bool,
}

impl S3ResolvedConfig {
    fn display_remote(&self) -> String {
        let base = self.endpoint.as_str().trim_end_matches('/');
        if self.prefix.is_empty() {
            format!("{base}/{}", self.bucket)
        } else {
            format!("{base}/{}/{}", self.bucket, self.prefix)
        }
    }

    fn display_branch(&self) -> String {
        if self.prefix.is_empty() {
            self.bucket.clone()
        } else {
            format!("{}/{}", self.bucket, self.prefix)
        }
    }

    fn full_key(&self, rel_path: &str) -> String {
        let clean = rel_path.trim_start_matches('/');
        if self.prefix.is_empty() {
            clean.to_string()
        } else if clean.is_empty() {
            format!("{}/", self.prefix)
        } else {
            format!("{}/{}", self.prefix, clean)
        }
    }

    fn strip_prefix(&self, key: &str) -> Option<String> {
        if self.prefix.is_empty() {
            let trimmed = key.trim_start_matches('/');
            if trimmed.is_empty() || trimmed.ends_with('/') {
                None
            } else {
                Some(trimmed.to_string())
            }
        } else {
            let expected = format!("{}/", self.prefix);
            let rel = key.strip_prefix(&expected)?;
            if rel.is_empty() || rel.ends_with('/') {
                None
            } else {
                Some(rel.to_string())
            }
        }
    }

    fn manifest_key(&self) -> String {
        self.full_key(MANIFEST_FILENAME)
    }

    fn build_request_url(
        &self,
        key: Option<&str>,
        query: &[(&str, &str)],
    ) -> Result<(String, String, String)> {
        let scheme = self.endpoint.scheme();
        let raw_host = self
            .endpoint
            .host_str()
            .ok_or_else(|| DockForgeError::InvalidInput("S3 Endpoint 缺少主机名".to_string()))?;
        let base_port = self.endpoint.port();
        let base_path = self.endpoint.path().trim_end_matches('/');

        let (host_header, url_host, path_prefix) = if self.force_path_style {
            let hh = match base_port {
                Some(p) => format!("{raw_host}:{p}"),
                None => raw_host.to_string(),
            };
            let bp = if base_path.is_empty() {
                format!("/{}", encode_uri_segment(&self.bucket))
            } else {
                format!("{base_path}/{}", encode_uri_segment(&self.bucket))
            };
            (hh.clone(), hh, bp)
        } else {
            let vhost = format!("{}.{raw_host}", self.bucket);
            let hh = match base_port {
                Some(p) => format!("{vhost}:{p}"),
                None => vhost,
            };
            let bp = base_path.to_string();
            (hh.clone(), hh, bp)
        };

        let canonical_uri = match key {
            Some(k) if !k.is_empty() => format!("{path_prefix}/{}", encode_s3_key(k)),
            _ => {
                if path_prefix.is_empty() {
                    "/".to_string()
                } else {
                    path_prefix
                }
            }
        };

        let canonical_query = build_canonical_query(query);
        let full_url = if canonical_query.is_empty() {
            format!("{scheme}://{url_host}{canonical_uri}")
        } else {
            format!("{scheme}://{url_host}{canonical_uri}?{canonical_query}")
        };

        Ok((full_url, host_header, canonical_uri))
    }
}

#[derive(Clone)]
pub struct S3SyncEngine {
    secrets: Arc<dyn SecretStore>,
    client: Client,
}

impl S3SyncEngine {
    pub fn new(secrets: Arc<dyn SecretStore>) -> Self {
        let client = Client::builder().build().unwrap_or_else(|_| Client::new());
        Self { secrets, client }
    }

    pub fn has_secret(&self, config: &SyncConfig) -> bool {
        let account = s3_secret_account_key(&config.s3_endpoint, &config.s3_bucket);
        self.secrets
            .get_secret(SECRET_SERVICE_NAME, &account)
            .ok()
            .flatten()
            .is_some()
    }

    fn resolve_config(&self, config: &SyncConfig) -> Result<S3ResolvedConfig> {
        let raw_endpoint = config.s3_endpoint.trim().trim_end_matches('/');
        if raw_endpoint.is_empty() {
            return Err(DockForgeError::InvalidInput(
                "请先填写 S3 Endpoint（例如 http://127.0.0.1:19000）".to_string(),
            ));
        }
        let endpoint = Url::parse(raw_endpoint)
            .map_err(|e| DockForgeError::InvalidInput(format!("S3 Endpoint 格式无效: {e}")))?;
        if endpoint.scheme() != "http" && endpoint.scheme() != "https" {
            return Err(DockForgeError::InvalidInput(
                "S3 Endpoint 仅支持 http:// 或 https://".to_string(),
            ));
        }

        let bucket = config.s3_bucket.trim();
        if bucket.is_empty() {
            return Err(DockForgeError::InvalidInput(
                "请先填写 S3 存储桶名称（Bucket）".to_string(),
            ));
        }

        let access_key = config.s3_access_key.trim();
        if access_key.is_empty() {
            return Err(DockForgeError::InvalidInput(
                "请先填写 S3 Access Key".to_string(),
            ));
        }

        let account = s3_secret_account_key(raw_endpoint, bucket);
        let secret_key = self
            .secrets
            .get_secret(SECRET_SERVICE_NAME, &account)
            .map_err(|e| DockForgeError::Sync(format!("读取 Secret Key 失败: {e}")))?
            .ok_or_else(|| {
                DockForgeError::InvalidInput(
                    "尚未保存 Secret Key，请在输入框填写并保存配置".to_string(),
                )
            })?;

        let region = if config.s3_region.trim().is_empty() {
            "us-east-1".to_string()
        } else {
            config.s3_region.trim().to_string()
        };

        let prefix = normalize_prefix(&config.s3_prefix);

        Ok(S3ResolvedConfig {
            endpoint,
            region,
            bucket: bucket.to_string(),
            prefix,
            access_key: access_key.to_string(),
            secret_key,
            force_path_style: config.s3_force_path_style,
        })
    }

    pub async fn status(&self, library_dir: &Path, config: &SyncConfig) -> SyncStatus {
        let has_token = self.has_secret(config);
        let resolved = match self.resolve_config(config) {
            Ok(cfg) => cfg,
            Err(err) => {
                return SyncStatus {
                    git_available: true,
                    initialized: false,
                    remote_url: non_empty_option(&config.s3_endpoint),
                    branch: non_empty_option(&config.s3_bucket),
                    ahead: 0,
                    behind: 0,
                    changed_files: Vec::new(),
                    has_conflicts: false,
                    has_token,
                    message: Some(err.to_string()),
                };
            }
        };

        let exists = match self.head_bucket(&resolved).await {
            Ok(v) => v,
            Err(err) => {
                return SyncStatus {
                    git_available: true,
                    initialized: false,
                    remote_url: Some(resolved.display_remote()),
                    branch: Some(resolved.display_branch()),
                    ahead: 0,
                    behind: 0,
                    changed_files: Vec::new(),
                    has_conflicts: false,
                    has_token,
                    message: Some(err.to_string()),
                };
            }
        };

        if !exists {
            return SyncStatus {
                git_available: true,
                initialized: false,
                remote_url: Some(resolved.display_remote()),
                branch: Some(resolved.display_branch()),
                ahead: 0,
                behind: 0,
                changed_files: Vec::new(),
                has_conflicts: false,
                has_token,
                message: Some(format!(
                    "存储桶 {} 尚未创建，点击“连接 / 初始化存储桶”将自动创建",
                    resolved.bucket
                )),
            };
        }

        let local_files =
            scan_local_files(library_dir, &config.include_env_stacks).unwrap_or_default();
        let manifest = self.fetch_manifest(&resolved).await.ok().flatten();

        let mut remote_entries: BTreeMap<String, ManifestEntry> = BTreeMap::new();
        if let Some(m) = manifest {
            remote_entries = m.files;
        } else if let Ok(keys) = self.list_all_objects(&resolved).await {
            for key in keys {
                if let Some(rel) = resolved.strip_prefix(&key) {
                    if rel != MANIFEST_FILENAME {
                        remote_entries.insert(
                            rel,
                            ManifestEntry {
                                sha256: String::new(),
                                size: 0,
                            },
                        );
                    }
                }
            }
        }

        let mut ahead = 0usize;
        let mut behind = 0usize;
        let mut changed_set = BTreeSet::new();

        for (rel, local) in &local_files {
            match remote_entries.get(rel) {
                None => {
                    ahead += 1;
                    changed_set.insert(rel.clone());
                }
                Some(rem) if !rem.sha256.is_empty() && rem.sha256 != local.sha256 => {
                    ahead += 1;
                    changed_set.insert(rel.clone());
                }
                _ => {}
            }
        }

        for rel in remote_entries.keys() {
            if !local_files.contains_key(rel) {
                behind += 1;
                changed_set.insert(rel.clone());
            }
        }

        SyncStatus {
            git_available: true,
            initialized: true,
            remote_url: Some(resolved.display_remote()),
            branch: Some(resolved.display_branch()),
            ahead,
            behind,
            changed_files: changed_set.into_iter().collect(),
            has_conflicts: false,
            has_token,
            message: None,
        }
    }

    pub async fn init_or_connect(
        &self,
        library_dir: &Path,
        config: &SyncConfig,
    ) -> Result<SyncStatus> {
        let resolved = self.resolve_config(config)?;
        fs::create_dir_all(library_dir)?;

        if !self.head_bucket(&resolved).await? {
            self.create_bucket(&resolved).await?;
        }

        let local_files = scan_local_files(library_dir, &config.include_env_stacks)?;
        if local_files.is_empty() {
            let remote_keys = self.list_all_objects(&resolved).await.unwrap_or_default();
            let has_remote_data = remote_keys.iter().any(|k| {
                resolved
                    .strip_prefix(k)
                    .is_some_and(|rel| rel != MANIFEST_FILENAME)
            });
            if has_remote_data {
                let _ = self.pull(library_dir, config).await?;
            }
        }

        Ok(self.status(library_dir, config).await)
    }

    pub async fn commit_and_push(
        &self,
        library_dir: &Path,
        config: &SyncConfig,
        commit_message: &str,
    ) -> Result<String> {
        let resolved = self.resolve_config(config)?;
        fs::create_dir_all(library_dir)?;

        if !self.head_bucket(&resolved).await? {
            self.create_bucket(&resolved).await?;
        }

        let local_files = scan_local_files(library_dir, &config.include_env_stacks)?;
        let prev_manifest = self.fetch_manifest(&resolved).await.ok().flatten();
        let prev_entries = prev_manifest.map(|m| m.files).unwrap_or_default();

        let mut uploaded = 0usize;
        let mut deleted = 0usize;
        let mut next_entries = BTreeMap::new();

        for (rel, record) in &local_files {
            next_entries.insert(
                rel.clone(),
                ManifestEntry {
                    sha256: record.sha256.clone(),
                    size: record.size,
                },
            );
            let unchanged = prev_entries
                .get(rel)
                .is_some_and(|prev| prev.sha256 == record.sha256 && prev.size == record.size);
            if !unchanged {
                let data = fs::read(&record.abs_path)?;
                let content_type = guess_content_type(rel);
                self.put_object(&resolved, &resolved.full_key(rel), data, content_type)
                    .await?;
                uploaded += 1;
            }
        }

        for old_rel in prev_entries.keys() {
            if !local_files.contains_key(old_rel) {
                self.delete_object(&resolved, &resolved.full_key(old_rel))
                    .await?;
                deleted += 1;
            }
        }

        let msg = if commit_message.trim().is_empty() {
            "chore: sync dockforge templates".to_string()
        } else {
            commit_message.trim().to_string()
        };
        let manifest = SyncManifest {
            version: 1,
            updated_at: Utc::now().to_rfc3339(),
            message: msg,
            files: next_entries,
        };
        let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
        self.put_object(
            &resolved,
            &resolved.manifest_key(),
            manifest_bytes,
            "application/json",
        )
        .await?;

        Ok(format!(
            "S3 同步上传完成（上传 {uploaded} 个，删除 {deleted} 个，共 {} 个文件）",
            local_files.len()
        ))
    }

    pub async fn pull(&self, library_dir: &Path, config: &SyncConfig) -> Result<String> {
        let resolved = self.resolve_config(config)?;
        fs::create_dir_all(library_dir)?;

        if !self.head_bucket(&resolved).await? {
            return Err(DockForgeError::Sync(format!(
                "存储桶 {} 不存在，请先初始化连接",
                resolved.bucket
            )));
        }

        let manifest = self.fetch_manifest(&resolved).await.ok().flatten();
        let keys = self.list_all_objects(&resolved).await?;
        let local_files = scan_local_files(library_dir, &config.include_env_stacks)?;

        let mut downloaded = 0usize;
        let mut skipped = 0usize;

        for key in keys {
            let Some(rel) = resolved.strip_prefix(&key) else {
                continue;
            };
            if rel == MANIFEST_FILENAME {
                continue;
            }
            if !is_safe_relative_path(&rel) {
                return Err(DockForgeError::SecurityViolation(format!(
                    "拒绝拉取不安全路径: {rel}"
                )));
            }

            if let Some(m) = &manifest {
                if let (Some(rem_entry), Some(local_rec)) =
                    (m.files.get(&rel), local_files.get(&rel))
                {
                    if !rem_entry.sha256.is_empty() && rem_entry.sha256 == local_rec.sha256 {
                        skipped += 1;
                        continue;
                    }
                }
            }

            let bytes = self.get_object(&resolved, &key).await?;
            let target = library_dir.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&target, bytes)?;
            downloaded += 1;
        }

        Ok(format!(
            "S3 拉取完成（下载 {downloaded} 个，跳过未变更 {skipped} 个）"
        ))
    }

    async fn head_bucket(&self, cfg: &S3ResolvedConfig) -> Result<bool> {
        let resp = self
            .send_signed(cfg, Method::HEAD, None, &[], Vec::new(), None)
            .await?;
        match resp.status() {
            s if s.is_success() => Ok(true),
            StatusCode::NOT_FOUND => Ok(false),
            StatusCode::FORBIDDEN => Err(DockForgeError::Sync(
                "S3 访问被拒绝 (403)，请检查 Access Key / Secret Key 与存储桶权限".to_string(),
            )),
            s => {
                let text = resp.text().await.unwrap_or_default();
                Err(DockForgeError::Sync(format!(
                    "检查 S3 存储桶失败 ({s}): {}",
                    text.trim()
                )))
            }
        }
    }

    async fn create_bucket(&self, cfg: &S3ResolvedConfig) -> Result<()> {
        let body = if cfg.region == "us-east-1" {
            Vec::new()
        } else {
            format!(
                "<CreateBucketConfiguration xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"><LocationConstraint>{}</LocationConstraint></CreateBucketConfiguration>",
                cfg.region
            )
            .into_bytes()
        };
        let resp = self
            .send_signed(cfg, Method::PUT, None, &[], body, None)
            .await?;
        let status = resp.status();
        if status.is_success() || status == StatusCode::CONFLICT {
            return Ok(());
        }
        let text = resp.text().await.unwrap_or_default();
        Err(DockForgeError::Sync(format!(
            "创建存储桶 {} 失败 ({status}): {}",
            cfg.bucket,
            text.trim()
        )))
    }

    async fn list_all_objects(&self, cfg: &S3ResolvedConfig) -> Result<Vec<String>> {
        let mut keys = Vec::new();
        let mut continuation: Option<String> = None;
        let list_prefix = if cfg.prefix.is_empty() {
            String::new()
        } else {
            format!("{}/", cfg.prefix)
        };

        loop {
            let mut query = vec![("list-type", "2")];
            if !list_prefix.is_empty() {
                query.push(("prefix", list_prefix.as_str()));
            }
            if let Some(tok) = continuation.as_deref() {
                query.push(("continuation-token", tok));
            }
            let resp = self
                .send_signed(cfg, Method::GET, None, &query, Vec::new(), None)
                .await?;
            let status = resp.status();
            if !status.is_success() {
                let text = resp.text().await.unwrap_or_default();
                return Err(DockForgeError::Sync(format!(
                    "列举 S3 对象失败 ({status}): {}",
                    text.trim()
                )));
            }
            let xml = resp
                .text()
                .await
                .map_err(|e| DockForgeError::Sync(format!("读取 S3 对象列表响应失败: {e}")))?;
            let page = parse_list_objects_v2_xml(&xml);
            keys.extend(page.keys);
            if page.is_truncated {
                if let Some(next_tok) = page.next_continuation_token {
                    continuation = Some(next_tok);
                    continue;
                }
            }
            break;
        }
        Ok(keys)
    }

    async fn fetch_manifest(&self, cfg: &S3ResolvedConfig) -> Result<Option<SyncManifest>> {
        let key = cfg.manifest_key();
        let resp = self
            .send_signed(cfg, Method::GET, Some(&key), &[], Vec::new(), None)
            .await?;
        if resp.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(DockForgeError::Sync(format!(
                "读取同步清单失败 ({status}): {}",
                text.trim()
            )));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| DockForgeError::Sync(format!("下载同步清单失败: {e}")))?;
        let manifest: SyncManifest = serde_json::from_slice(&bytes)?;
        Ok(Some(manifest))
    }

    async fn put_object(
        &self,
        cfg: &S3ResolvedConfig,
        key: &str,
        body: Vec<u8>,
        content_type: &str,
    ) -> Result<()> {
        let resp = self
            .send_signed(cfg, Method::PUT, Some(key), &[], body, Some(content_type))
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(DockForgeError::Sync(format!(
                "上传 S3 对象 {key} 失败 ({status}): {}",
                text.trim()
            )));
        }
        Ok(())
    }

    async fn get_object(&self, cfg: &S3ResolvedConfig, key: &str) -> Result<Vec<u8>> {
        let resp = self
            .send_signed(cfg, Method::GET, Some(key), &[], Vec::new(), None)
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(DockForgeError::Sync(format!(
                "下载 S3 对象 {key} 失败 ({status}): {}",
                text.trim()
            )));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| DockForgeError::Sync(format!("读取 S3 对象 {key} 失败: {e}")))?;
        Ok(bytes.to_vec())
    }

    async fn delete_object(&self, cfg: &S3ResolvedConfig, key: &str) -> Result<()> {
        let resp = self
            .send_signed(cfg, Method::DELETE, Some(key), &[], Vec::new(), None)
            .await?;
        let status = resp.status();
        if status.is_success() || status == StatusCode::NOT_FOUND {
            return Ok(());
        }
        let text = resp.text().await.unwrap_or_default();
        Err(DockForgeError::Sync(format!(
            "删除 S3 对象 {key} 失败 ({status}): {}",
            text.trim()
        )))
    }

    async fn send_signed(
        &self,
        cfg: &S3ResolvedConfig,
        method: Method,
        key: Option<&str>,
        query: &[(&str, &str)],
        body: Vec<u8>,
        content_type: Option<&str>,
    ) -> Result<reqwest::Response> {
        let (full_url, host_header, canonical_uri) = cfg.build_request_url(key, query)?;
        let now = Utc::now();
        let signed = sign_s3_request(
            method.as_str(),
            &canonical_uri,
            query,
            &host_header,
            &body,
            &cfg.access_key,
            &cfg.secret_key,
            &cfg.region,
            now,
        );

        let mut req = self
            .client
            .request(method, &full_url)
            .header(HOST, host_header)
            .header("x-amz-content-sha256", signed.payload_hash)
            .header("x-amz-date", signed.amz_date)
            .header(AUTHORIZATION, signed.authorization);
        if let Some(ct) = content_type {
            req = req.header(CONTENT_TYPE, ct);
        }
        if !body.is_empty() {
            req = req.body(body);
        }
        req.send()
            .await
            .map_err(|e| DockForgeError::Sync(format!("请求 S3 服务失败: {e}")))
    }
}

#[derive(Debug, Clone)]
struct SignedHeaders {
    authorization: String,
    amz_date: String,
    payload_hash: String,
}

#[allow(clippy::too_many_arguments)]
fn sign_s3_request(
    method: &str,
    canonical_uri: &str,
    query: &[(&str, &str)],
    host: &str,
    body: &[u8],
    access_key: &str,
    secret_key: &str,
    region: &str,
    now: DateTime<Utc>,
) -> SignedHeaders {
    let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
    let date_stamp = now.format("%Y%m%d").to_string();
    let payload_hash = if body.is_empty() {
        EMPTY_PAYLOAD_SHA256.to_string()
    } else {
        sha256_hex(body)
    };

    let canonical_query = build_canonical_query(query);
    let canonical_headers =
        format!("host:{host}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{amz_date}\n");
    let signed_headers = "host;x-amz-content-sha256;x-amz-date";

    let canonical_request = format!(
        "{method}\n{canonical_uri}\n{canonical_query}\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
    );
    let credential_scope = format!("{date_stamp}/{region}/s3/aws4_request");
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{credential_scope}\n{}",
        sha256_hex(canonical_request.as_bytes())
    );

    let k_date = hmac_sha256(
        format!("AWS4{secret_key}").as_bytes(),
        date_stamp.as_bytes(),
    );
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, b"s3");
    let k_signing = hmac_sha256(&k_service, b"aws4_request");
    let signature = hex::encode(hmac_sha256(&k_signing, string_to_sign.as_bytes()));

    let authorization = format!(
        "AWS4-HMAC-SHA256 Credential={access_key}/{credential_scope}, SignedHeaders={signed_headers}, Signature={signature}"
    );

    SignedHeaders {
        authorization,
        amz_date,
        payload_hash,
    }
}

fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

/// Pure-Rust RFC 2104 HMAC-SHA256 built directly on `sha2::Sha256`.
fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    const BLOCK_SIZE: usize = 64;
    let mut key_block = [0u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let mut h = Sha256::new();
        h.update(key);
        let digest = h.finalize();
        key_block[..32].copy_from_slice(&digest);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; BLOCK_SIZE];
    let mut opad = [0x5cu8; BLOCK_SIZE];
    for i in 0..BLOCK_SIZE {
        ipad[i] ^= key_block[i];
        opad[i] ^= key_block[i];
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(data);
    let inner_digest = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_digest);
    let outer_digest = outer.finalize();

    let mut out = [0u8; 32];
    out.copy_from_slice(&outer_digest);
    out
}

fn build_canonical_query(query: &[(&str, &str)]) -> String {
    let mut pairs: Vec<(String, String)> = query
        .iter()
        .map(|(k, v)| (encode_uri_segment(k), encode_uri_segment(v)))
        .collect();
    pairs.sort();
    pairs
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&")
}

fn encode_s3_key(key: &str) -> String {
    key.split('/')
        .map(encode_uri_segment)
        .collect::<Vec<_>>()
        .join("/")
}

/// AWS SigV4 URI encoding: unreserved chars are A-Z a-z 0-9 - _ . ~
fn encode_uri_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        let is_unreserved =
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if is_unreserved {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn normalize_prefix(prefix: &str) -> String {
    prefix
        .trim()
        .replace('\\', "/")
        .trim_matches('/')
        .to_string()
}

fn non_empty_option(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn is_safe_relative_path(rel: &str) -> bool {
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\\') {
        return false;
    }
    let path = Path::new(rel);
    for comp in path.components() {
        match comp {
            Component::Normal(_) => {}
            _ => return false,
        }
    }
    true
}

fn guess_content_type(rel_path: &str) -> &'static str {
    let lower = rel_path.to_lowercase();
    if lower.ends_with(".yaml") || lower.ends_with(".yml") {
        "application/yaml"
    } else if lower.ends_with(".json") {
        "application/json"
    } else if lower.ends_with(".md") {
        "text/markdown; charset=utf-8"
    } else {
        "text/plain; charset=utf-8"
    }
}

fn scan_local_files(
    library_dir: &Path,
    include_env_stacks: &[String],
) -> Result<BTreeMap<String, LocalFileRecord>> {
    let mut out = BTreeMap::new();
    if !library_dir.exists() {
        return Ok(out);
    }
    let allowed: BTreeSet<String> = include_env_stacks
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    walk_dir(library_dir, library_dir, &allowed, &mut out)?;
    Ok(out)
}

fn walk_dir(
    root: &Path,
    current: &Path,
    allowed_env_stacks: &BTreeSet<String>,
    out: &mut BTreeMap<String, LocalFileRecord>,
) -> Result<()> {
    for entry in fs::read_dir(current)? {
        let entry = entry?;
        let path = entry.path();
        let file_name = entry.file_name().to_string_lossy().into_owned();
        if matches!(
            file_name.as_str(),
            ".git" | ".gitignore" | ".DS_Store" | "Thumbs.db" | MANIFEST_FILENAME
        ) {
            continue;
        }
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            walk_dir(root, &path, allowed_env_stacks, out)?;
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .map_err(|e| DockForgeError::Sync(format!("计算相对路径失败: {e}")))?
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");

        if is_sensitive_filename(&file_name) {
            let stack_name = rel.split('/').next().unwrap_or("");
            if !allowed_env_stacks.contains(stack_name) {
                continue;
            }
        }

        let bytes = fs::read(&path)?;
        out.insert(
            rel,
            LocalFileRecord {
                abs_path: path,
                sha256: sha256_hex(&bytes),
                size: bytes.len() as u64,
            },
        );
    }
    Ok(())
}

fn parse_list_objects_v2_xml(xml: &str) -> ListObjectsPage {
    let mut keys = Vec::new();
    let mut search = xml;
    while let Some(start_idx) = search.find("<Contents>") {
        let after_start = &search[start_idx + "<Contents>".len()..];
        let Some(end_idx) = after_start.find("</Contents>") else {
            break;
        };
        let block = &after_start[..end_idx];
        if let Some(raw_key) = extract_xml_tag(block, "Key") {
            let decoded = decode_xml_entities(&raw_key);
            if !decoded.is_empty() {
                keys.push(decoded);
            }
        }
        search = &after_start[end_idx + "</Contents>".len()..];
    }

    let is_truncated =
        extract_xml_tag(xml, "IsTruncated").is_some_and(|v| v.trim().eq_ignore_ascii_case("true"));
    let next_continuation_token =
        extract_xml_tag(xml, "NextContinuationToken").map(|v| decode_xml_entities(&v));

    ListObjectsPage {
        keys,
        is_truncated,
        next_continuation_token,
    }
}

fn extract_xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let rest = &xml[start..];
    let end = rest.find(&close)?;
    Some(rest[..end].to_string())
}

fn decode_xml_entities(input: &str) -> String {
    input
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::InMemorySecretStore;
    use chrono::TimeZone;
    use dockforge_core::GitProvider;
    use std::collections::HashMap;
    use std::sync::Mutex;
    use tempfile::tempdir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn hmac_sha256_and_sigv4_signature_are_deterministic() {
        // RFC 4231 Test Case 2 ("Jefe" / "what do ya want for nothing?")
        let mac = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(
            hex::encode(mac),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );

        let now = Utc.with_ymd_and_hms(2026, 12, 26, 2, 0, 0).unwrap();
        let signed = sign_s3_request(
            "GET",
            "/dockforge",
            &[("prefix", "library/"), ("list-type", "2")],
            "127.0.0.1:19000",
            b"",
            "rustfsadmin",
            "rustfsadmin",
            "us-east-1",
            now,
        );
        assert_eq!(signed.amz_date, "20261226T020000Z");
        assert_eq!(signed.payload_hash, EMPTY_PAYLOAD_SHA256);
        assert!(signed.authorization.starts_with(
            "AWS4-HMAC-SHA256 Credential=rustfsadmin/20261226/us-east-1/s3/aws4_request"
        ));
        assert!(signed
            .authorization
            .contains("SignedHeaders=host;x-amz-content-sha256;x-amz-date, Signature="));
    }

    #[test]
    fn parses_list_objects_v2_xml_with_entities_and_pagination() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<ListBucketResult>
  <IsTruncated>true</IsTruncated>
  <NextContinuationToken>tok&amp;1</NextContinuationToken>
  <Contents><Key>library/rustfs/compose.yaml</Key></Contents>
  <Contents><Key>library/a&amp;b/README.md</Key></Contents>
</ListBucketResult>"#;
        let page = parse_list_objects_v2_xml(xml);
        assert!(page.is_truncated);
        assert_eq!(page.next_continuation_token.as_deref(), Some("tok&1"));
        assert_eq!(
            page.keys,
            vec!["library/rustfs/compose.yaml", "library/a&b/README.md"]
        );
    }

    #[derive(Default)]
    struct MockS3State {
        buckets: HashMap<String, HashMap<String, Vec<u8>>>,
    }

    async fn spawn_mock_s3() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let state = Arc::new(Mutex::new(MockS3State::default()));

        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let state = state.clone();
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 4096];
                    let header_end;
                    loop {
                        let n = match socket.read(&mut tmp).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => n,
                        };
                        buf.extend_from_slice(&tmp[..n]);
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            header_end = pos + 4;
                            break;
                        }
                    }
                    let header_str = String::from_utf8_lossy(&buf[..header_end]).into_owned();
                    let mut lines = header_str.lines();
                    let req_line = lines.next().unwrap_or("");
                    let mut parts = req_line.split_whitespace();
                    let method = parts.next().unwrap_or("");
                    let target = parts.next().unwrap_or("/");
                    let content_len: usize = lines
                        .find_map(|l| {
                            let (k, v) = l.split_once(':')?;
                            if k.eq_ignore_ascii_case("content-length") {
                                v.trim().parse().ok()
                            } else {
                                None
                            }
                        })
                        .unwrap_or(0);

                    let mut body = buf[header_end..].to_vec();
                    while body.len() < content_len {
                        let n = match socket.read(&mut tmp).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => n,
                        };
                        body.extend_from_slice(&tmp[..n]);
                    }
                    body.truncate(content_len);

                    let (path, query) = target.split_once('?').unwrap_or((target, ""));
                    let trimmed = path.trim_start_matches('/');
                    let (bucket, key) = match trimmed.split_once('/') {
                        Some((b, k)) => (b.to_string(), Some(k.to_string())),
                        None => (trimmed.to_string(), None),
                    };

                    let (status, resp_body) = {
                        let mut guard = state.lock().unwrap();
                        match (method, key) {
                            ("HEAD", None) => {
                                if guard.buckets.contains_key(&bucket) {
                                    ("200 OK", Vec::new())
                                } else {
                                    ("404 Not Found", Vec::new())
                                }
                            }
                            ("PUT", None) => {
                                guard.buckets.entry(bucket).or_default();
                                ("200 OK", Vec::new())
                            }
                            ("GET", None) => {
                                if let Some(objects) = guard.buckets.get(&bucket) {
                                    let prefix = query
                                        .split('&')
                                        .find_map(|kv| kv.strip_prefix("prefix="))
                                        .unwrap_or("")
                                        .replace("%2F", "/");
                                    let mut items = String::new();
                                    for k in objects.keys() {
                                        if prefix.is_empty() || k.starts_with(&prefix) {
                                            items.push_str(&format!(
                                                "<Contents><Key>{k}</Key></Contents>"
                                            ));
                                        }
                                    }
                                    let xml = format!(
                                        "<ListBucketResult><IsTruncated>false</IsTruncated>{items}</ListBucketResult>"
                                    );
                                    ("200 OK", xml.into_bytes())
                                } else {
                                    ("404 Not Found", Vec::new())
                                }
                            }
                            ("PUT", Some(k)) => {
                                guard.buckets.entry(bucket).or_default().insert(k, body);
                                ("200 OK", Vec::new())
                            }
                            ("GET", Some(k)) => {
                                match guard.buckets.get(&bucket).and_then(|b| b.get(&k)) {
                                    Some(data) => ("200 OK", data.clone()),
                                    None => ("404 Not Found", Vec::new()),
                                }
                            }
                            ("DELETE", Some(k)) => {
                                if let Some(b) = guard.buckets.get_mut(&bucket) {
                                    b.remove(&k);
                                }
                                ("204 No Content", Vec::new())
                            }
                            _ => ("400 Bad Request", Vec::new()),
                        }
                    };

                    let resp = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        resp_body.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    let _ = socket.write_all(&resp_body).await;
                });
            }
        });

        format!("http://{addr}")
    }

    #[tokio::test]
    async fn full_s3_sync_roundtrip_auto_bucket_env_filter_and_delete() {
        let endpoint = spawn_mock_s3().await;
        let lib_a = tempdir().unwrap();
        let lib_b = tempdir().unwrap();

        let store = Arc::new(InMemorySecretStore::default());
        let account = s3_secret_account_key(&endpoint, "dockforge");
        store
            .set_secret(SECRET_SERVICE_NAME, &account, "rustfsadmin")
            .unwrap();
        let engine = S3SyncEngine::new(store);

        let cfg = SyncConfig {
            provider: GitProvider::S3,
            s3_endpoint: endpoint,
            s3_region: "us-east-1".to_string(),
            s3_bucket: "dockforge".to_string(),
            s3_prefix: "library".to_string(),
            s3_access_key: "rustfsadmin".to_string(),
            s3_force_path_style: true,
            ..Default::default()
        };

        // Bucket missing before init
        let before = engine.status(lib_a.path(), &cfg).await;
        assert!(!before.initialized);

        // init_or_connect auto-creates bucket
        let st_a = engine.init_or_connect(lib_a.path(), &cfg).await.unwrap();
        assert!(st_a.initialized);

        // Write stack files + sensitive .env
        let stack_a = lib_a.path().join("rustfs");
        fs::create_dir_all(&stack_a).unwrap();
        fs::write(stack_a.join("compose.yaml"), "services:\n  rustfs: {}\n").unwrap();
        fs::write(stack_a.join(".env"), "SECRET=never_upload\n").unwrap();

        let push_msg = engine
            .commit_and_push(lib_a.path(), &cfg, "feat: add rustfs")
            .await
            .unwrap();
        assert!(push_msg.contains("上传 1 个"));

        // Second device auto-pulls on init_or_connect and does NOT receive .env
        let st_b = engine.init_or_connect(lib_b.path(), &cfg).await.unwrap();
        assert!(st_b.initialized);
        assert!(lib_b.path().join("rustfs").join("compose.yaml").exists());
        assert!(!lib_b.path().join("rustfs").join(".env").exists());

        // Modify on A and add a second file
        fs::write(
            stack_a.join("compose.yaml"),
            "services:\n  rustfs:\n    image: rustfs/rustfs:latest\n",
        )
        .unwrap();
        fs::write(stack_a.join("README.md"), "# rustfs\n").unwrap();
        engine
            .commit_and_push(lib_a.path(), &cfg, "feat: update")
            .await
            .unwrap();

        let b_status = engine.status(lib_b.path(), &cfg).await;
        assert_eq!(b_status.behind, 1);
        assert!(b_status
            .changed_files
            .contains(&"rustfs/README.md".to_string()));

        engine.pull(lib_b.path(), &cfg).await.unwrap();
        let updated = fs::read_to_string(lib_b.path().join("rustfs").join("compose.yaml")).unwrap();
        assert!(updated.contains("rustfs/rustfs:latest"));
        assert!(lib_b.path().join("rustfs").join("README.md").exists());

        // Delete README on A and push
        fs::remove_file(stack_a.join("README.md")).unwrap();
        let del_msg = engine
            .commit_and_push(lib_a.path(), &cfg, "chore: remove readme")
            .await
            .unwrap();
        assert!(del_msg.contains("删除 1 个"));
    }
}
