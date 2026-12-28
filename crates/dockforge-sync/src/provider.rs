use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use dockforge_core::GitProvider;

pub fn default_username_for_provider(provider: GitProvider, configured: &str) -> String {
    let trimmed = configured.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    match provider {
        GitProvider::Github => "x-access-token".to_string(),
        GitProvider::Gitee => "oauth2".to_string(),
        GitProvider::S3 => "s3".to_string(),
        GitProvider::Gitea | GitProvider::Custom => "git".to_string(),
    }
}

pub fn build_basic_auth_header(username: &str, token: &str) -> String {
    let raw = format!("{username}:{token}");
    let encoded = STANDARD.encode(raw.as_bytes());
    format!("Authorization: Basic {encoded}")
}

pub fn provider_hint(provider: GitProvider) -> &'static str {
    match provider {
        GitProvider::Github => "https://github.com/<owner>/<repo>.git",
        GitProvider::Gitea => "https://gitea.example.com/<owner>/<repo>.git",
        GitProvider::Gitee => "https://gitee.com/<owner>/<repo>.git",
        GitProvider::S3 => "http://127.0.0.1:19000",
        GitProvider::Custom => "https://git.example.com/<owner>/<repo>.git",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_header_encodes_credentials() {
        let header = build_basic_auth_header("x-access-token", "ghp_secret");
        assert!(header.starts_with("Authorization: Basic "));
        assert!(!header.contains("ghp_secret"));
    }

    #[test]
    fn provider_default_usernames() {
        assert_eq!(
            default_username_for_provider(GitProvider::Github, ""),
            "x-access-token"
        );
        assert_eq!(
            default_username_for_provider(GitProvider::Gitee, ""),
            "oauth2"
        );
        assert_eq!(
            default_username_for_provider(GitProvider::Gitea, "alice"),
            "alice"
        );
    }
}
