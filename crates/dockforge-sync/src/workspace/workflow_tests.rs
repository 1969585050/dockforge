use super::*;
use crate::InMemorySecretStore;
use serde_json::{json, Value};
use std::sync::Arc;

async fn action(dir: &Path, data: Value) -> Result<()> {
    let engine = GitSyncEngine::new(Arc::new(InMemorySecretStore::default()));
    let config = SyncConfig {
        commit_author_name: Some("Test".into()),
        commit_author_email: Some("test@example.com".into()),
        ..Default::default()
    };
    engine
        .git_action(dir, &config, serde_json::from_value(data).unwrap())
        .await
}

async fn git(dir: &Path, args: &[&str]) -> String {
    run_git(dir, args, None, None)
        .await
        .unwrap()
        .trim()
        .to_owned()
}

async fn init() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::write(dir.join(".gitignore"), "cache/\n").unwrap();
    action(dir, json!({"kind":"init"})).await.unwrap();
    fs::write(dir.join("compose.yml"), "initial").unwrap();
    git(dir, &["add", ".gitignore", "compose.yml"]).await;
    git(dir, &["commit", "-m", "first"]).await;
    tmp
}

#[tokio::test]
async fn sparse_log_pages_keep_the_first_match_after_the_cursor() {
    use std::io::Write;
    let tmp = init().await;
    let dir = tmp.path();
    let mut input = tempfile::NamedTempFile::new().unwrap();
    for i in 0..1206 {
        let kind = if i % 6 == 0 { "match" } else { "skip" };
        let subject = format!("{kind}-{i}");
        writeln!(input, "commit refs/heads/history\ncommitter Test <test@example.com> {} +0000\ndata {}\n{subject}\n", 1000000000 + i, subject.len()).unwrap();
    }
    let mut import = tokio::process::Command::new("git");
    #[cfg(windows)]
    import.creation_flags(0x0800_0000);
    let output = import
        .current_dir(dir)
        .args(["fast-import", "--quiet"])
        .stdin(std::fs::File::open(input.path()).unwrap())
        .output()
        .await
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let query = |offset: usize| {
        serde_json::from_value::<LogQuery>(json!({
            "reference": "refs/heads/history", "text": "^match-", "regex": true, "offset": offset,
        }))
        .unwrap()
    };
    let first = log_page(dir, query(0)).await.unwrap();
    assert_eq!(first.rows.len(), 200);
    assert_eq!(first.rows[0].subject, "match-1200");
    assert_eq!(first.rows[199].subject, "match-6");
    let last = log_page(dir, query(first.next.unwrap())).await.unwrap();
    assert_eq!(last.rows.len(), 1);
    assert_eq!(last.rows[0].subject, "match-0");
    assert!(last.next.is_none());
    let page = log_page(dir, LogQuery::default()).await.unwrap();
    assert_eq!(page.next, Some(200));
}

#[tokio::test]
async fn streamed_diff_preserves_unicode_newlines_and_sensitive_file_checks() {
    let tmp = init().await;
    let dir = tmp.path();
    let path = "compose.yml";
    fs::write(dir.join(path), "服务端口: 8080\n".repeat(12000)).unwrap();
    let expected = run_git(dir, &["diff", "--no-color", "HEAD", "--", path], None, None)
        .await
        .unwrap();
    let mut chunks = Vec::new();
    stream_diff(dir, path, None, |part| {
        chunks.push(part);
        Ok(())
    })
    .await
    .unwrap();
    assert!(chunks.len() > 1);
    assert_eq!(chunks.concat(), expected);
    let base = git(dir, &["rev-parse", "HEAD"]).await;
    git(dir, &["commit", "-am", "large"]).await;
    let range = GitRange {
        head: git(dir, &["rev-parse", "HEAD"]).await,
        base: Some(base),
    };
    chunks.clear();
    stream_diff(dir, path, Some(&range), |part| {
        chunks.push(part);
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(chunks.concat(), range.patch(dir, path).await.unwrap());
    fs::write(dir.join(".env"), "secret").unwrap();
    for revisions in [None, Some(&range)] {
        assert!(
            stream_diff(dir, ".env", revisions, |_| panic!("sensitive data"))
                .await
                .is_err()
        );
    }
}

#[tokio::test]
async fn checkout_verifies_tag_or_revision_and_protects_uncommitted_files() {
    let tmp = init().await;
    let dir = tmp.path();
    git(dir, &["tag", "release-1"]).await;
    let initial = git(dir, &["rev-parse", "HEAD"]).await;
    fs::write(dir.join("compose.yml"), "new").unwrap();
    git(dir, &["commit", "-am", "second"]).await;
    let second = git(dir, &["rev-parse", "HEAD"]).await;
    let checkout = |revision: &str| json!({"kind":"checkout","revision":revision});
    for invalid in ["--force", "HEAD:compose.yml", "not-found", "HEAD~1000"] {
        assert!(action(dir, checkout(invalid)).await.is_err());
    }
    fs::write(dir.join("compose.yml"), "unsaved").unwrap();
    assert!(action(dir, checkout("release-1")).await.is_err());
    assert_eq!(
        fs::read_to_string(dir.join("compose.yml")).unwrap(),
        "unsaved"
    );
    fs::write(dir.join("compose.yml"), "new").unwrap();
    action(dir, checkout("release-1")).await.unwrap();
    let detached = working_tree(dir).await.unwrap();
    assert!(detached.branch.is_none());
    assert_eq!(detached.head.as_deref(), Some(initial.as_str()));
    action(dir, checkout(&second[..9])).await.unwrap();
    assert_eq!(git(dir, &["rev-parse", "HEAD"]).await, second);
    action(dir, json!({"kind":"switch","branch":"main","create":false}))
        .await
        .unwrap();
}

#[tokio::test]
async fn linked_worktree_uses_new_branch_outside_project_library() {
    let tmp = init().await;
    let dir = tmp.path();
    let target = tempfile::tempdir().unwrap();
    let head = git(dir, &["rev-parse", "HEAD"]).await;
    let add = |branch: &str, folder: &Path| json!({"kind":"worktree","branch":branch,"directory":folder,"head":head});
    let inside = dir.join("inside");
    fs::create_dir(&inside).unwrap();
    assert!(action(dir, add("nested", &inside)).await.is_err());
    assert!(action(dir, add("--force", target.path())).await.is_err());
    action(dir, add("feature/debug", target.path()))
        .await
        .unwrap();
    assert_eq!(git(dir, &["branch", "--show-current"]).await, "main");
    assert_eq!(
        git(target.path(), &["branch", "--show-current"]).await,
        "feature/debug"
    );
    assert_eq!(git(target.path(), &["rev-parse", "HEAD"]).await, head);
    assert!(action(dir, add("other", target.path())).await.is_err());
}

#[tokio::test]
async fn squash_includes_root_preserves_later_commits_and_local_files() {
    let tmp = init().await;
    let dir = tmp.path();
    let first = git(dir, &["rev-parse", "HEAD"]).await;
    fs::write(dir.join("compose.yml"), "second").unwrap();
    git(dir, &["commit", "-am", "second"]).await;
    let second = git(dir, &["rev-parse", "HEAD"]).await;
    fs::write(dir.join("compose.yml"), "third").unwrap();
    git(dir, &["commit", "-am", "third"]).await;
    let head = git(dir, &["rev-parse", "HEAD"]).await;
    let tree = git(dir, &["rev-parse", "HEAD^{tree}"]).await;
    fs::write(dir.join("compose.yml"), "staged").unwrap();
    git(dir, &["add", "compose.yml"]).await;
    fs::write(dir.join("compose.yml"), "not staged").unwrap();
    let request = json!({"kind":"squash","branch":"main","head":head,"commits":[second,first],"message":"首次部署\n\n说明"});
    action(dir, request.clone()).await.unwrap();
    assert_eq!(git(dir, &["log", "--format=%s"]).await, "third\n首次部署");
    assert_eq!(
        git(dir, &["log", "-1", "--format=%b", "HEAD^"]).await,
        "说明"
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD^{tree}"]).await, tree);
    assert_eq!(git(dir, &["show", ":compose.yml"]).await, "staged");
    assert_eq!(
        fs::read_to_string(dir.join("compose.yml")).unwrap(),
        "not staged"
    );
    assert!(action(dir, request).await.is_err());
}

#[tokio::test]
async fn squash_only_accepts_consecutive_commits_on_current_branch() {
    let tmp = init().await;
    let dir = tmp.path();
    let first = git(dir, &["rev-parse", "HEAD"]).await;
    git(dir, &["commit", "--allow-empty", "-m", "second"]).await;
    let second = git(dir, &["rev-parse", "HEAD"]).await;
    git(dir, &["commit", "--allow-empty", "-m", "third"]).await;
    let head = git(dir, &["rev-parse", "HEAD"]).await;
    let request = |branch: &str, hashes: Value, message: &str| {
        json!({
            "kind":"squash","branch":branch,"head":head,"commits":hashes,"message":message
        })
    };
    for invalid in [
        request("main", json!([head]), "single"),
        request("main", json!([head, first]), "gap"),
        request("main", json!([head, second]), " "),
        request("other", json!([head, second]), "stale"),
        request("main", json!([head, head]), "duplicate"),
    ] {
        assert!(action(dir, invalid).await.is_err());
        assert_eq!(git(dir, &["rev-parse", "HEAD"]).await, head);
    }
    action(dir, request("main", json!([head, second]), "合并"))
        .await
        .unwrap();
    assert_eq!(git(dir, &["rev-parse", "HEAD^"]).await, first);
}

#[tokio::test]
async fn branch_menu_fetch_discovers_heads_without_touching_the_worktree_or_fetch_head() {
    let tmp = init().await;
    let dir = tmp.path();
    let remote = tempfile::tempdir().unwrap();
    git(remote.path(), &["init", "--bare", "-b", "main"]).await;
    action(
        dir,
        json!({"kind":"remote","name":"origin","url":remote.path()}),
    )
    .await
    .unwrap();
    git(dir, &["push", "-u", "origin", "main"]).await;
    git(
        dir,
        &[
            "config",
            "remote.origin.fetch",
            "+refs/heads/main:refs/remotes/origin/main",
        ],
    )
    .await;
    git(remote.path(), &["branch", "company", "main"]).await;
    git(remote.path(), &["tag", "unrelated", "main"]).await;
    fs::write(dir.join("compose.yml"), "staged").unwrap();
    git(dir, &["add", "compose.yml"]).await;
    fs::write(dir.join("compose.yml"), "edited").unwrap();
    fs::write(dir.join("extra"), "untracked").unwrap();
    let fetch_head = dir.join(".git/FETCH_HEAD");
    fs::write(&fetch_head, "pending pull").unwrap();
    let before = overview(dir).await.unwrap();
    assert_eq!(before.remote_branches, ["origin/main"]);
    let status = git(dir, &["status", "--porcelain"]).await;
    let index = git(dir, &["write-tree"]).await;
    action(
        dir,
        json!({"kind":"fetch","remote":"origin","background":true}),
    )
    .await
    .unwrap();
    let after = overview(dir).await.unwrap();
    assert_eq!(after.remote_branches, ["origin/company", "origin/main"]);
    assert_eq!(after.branches, before.branches);
    assert_eq!(after.tree.branch, before.tree.branch);
    assert_eq!(after.tree.head, before.tree.head);
    assert!(after.tags.is_empty());
    assert_eq!(git(dir, &["status", "--porcelain"]).await, status);
    assert_eq!(git(dir, &["write-tree"]).await, index);
    assert_eq!(fs::read_to_string(fetch_head).unwrap(), "pending pull");
}

#[tokio::test]
async fn branch_menu_creates_from_selected_ref_without_tracking_it() {
    let tmp = init().await;
    let dir = tmp.path();
    let first = git(dir, &["rev-parse", "HEAD"]).await;
    git(dir, &["branch", "feature/base"]).await;
    git(dir, &["update-ref", "refs/remotes/origin/company", &first]).await;
    fs::write(dir.join("compose.yml"), "second").unwrap();
    git(dir, &["commit", "-am", "second"]).await;
    let second = git(dir, &["rev-parse", "HEAD"]).await;
    let create = |branch: &str, start: &str| json!({"kind":"switch","create":true,"branch":branch,"start":start});
    for invalid in [
        "--force",
        "HEAD~1",
        "refs/tags/foo",
        "refs/heads/missing",
        "refs/heads/main~1",
    ] {
        assert!(action(dir, create("bad", invalid)).await.is_err());
    }
    assert!(action(
        dir,
        json!({"kind":"switch","create":false,"branch":"feature/base","start":"refs/heads/main"})
    )
    .await
    .is_err());
    assert!(action(dir, json!({"kind":"switch","create":true,"branch":"bad","start":"refs/heads/main","tracking":"origin/company"})).await.is_err());
    fs::write(dir.join("compose.yml"), "local changes").unwrap();
    assert!(action(dir, create("protected", "refs/heads/feature/base"))
        .await
        .is_err());
    assert_eq!(
        fs::read_to_string(dir.join("compose.yml")).unwrap(),
        "local changes"
    );
    fs::write(dir.join("compose.yml"), "second").unwrap();
    for (branch, start, expected) in [
        ("local-copy", "refs/heads/feature/base", &first),
        ("main-copy", "refs/heads/main", &second),
        ("remote-copy", "refs/remotes/origin/company", &first),
    ] {
        action(dir, create(branch, start)).await.unwrap();
        let tree = working_tree(dir).await.unwrap();
        assert_eq!(tree.branch.as_deref(), Some(branch));
        assert_eq!(tree.head.as_ref(), Some(expected));
        assert!(tree.upstream.is_none());
    }
}

#[tokio::test]
async fn checkout_remote_requires_an_existing_ref_and_sets_up_tracking() {
    let tmp = init().await;
    let dir = tmp.path();
    let remote = tempfile::tempdir().unwrap();
    git(remote.path(), &["init", "--bare", "-b", "main"]).await;
    action(
        dir,
        json!({"kind":"remote","name":"origin","url":remote.path()}),
    )
    .await
    .unwrap();
    git(
        dir,
        &["push", "origin", "main", "main:refs/heads/release/test"],
    )
    .await;
    git(dir, &["remote", "set-head", "origin", "main"]).await;
    let state = json!(overview(dir).await.unwrap());
    assert_eq!(
        state["remoteBranches"],
        json!(["origin/main", "origin/release/test"])
    );
    let switch = |tracking: &str| json!({"kind":"switch","create":true,"branch":"local-test","tracking":tracking});
    assert!(action(dir, switch("origin/missing")).await.is_err());
    action(dir, switch("origin/release/test")).await.unwrap();
    assert_eq!(
        git(dir, &["rev-parse", "--abbrev-ref", "@{u}"]).await,
        "origin/release/test"
    );
    assert!(action(dir, switch("origin/main")).await.is_err());
}

#[tokio::test]
async fn push_checks_intermediate_commits_and_rejects_stale_remote_history() {
    let tmp = init().await;
    let dir = tmp.path();
    let remote = tempfile::tempdir().unwrap();
    git(remote.path(), &["init", "--bare", "-b", "main"]).await;
    action(
        dir,
        json!({"kind":"remote","name":"origin","url":remote.path()}),
    )
    .await
    .unwrap();
    git(dir, &["push", "-u", "origin", "main"]).await;
    fs::write(dir.join(".env"), "EXAMPLE=unit-test").unwrap();
    git(dir, &["add", ".env"]).await;
    git(dir, &["commit", "-m", "added private file"]).await;
    fs::remove_file(dir.join(".env")).unwrap();
    git(dir, &["commit", "-am", "removed private file"]).await;
    let engine = GitSyncEngine::new(Arc::new(InMemorySecretStore::default()));
    let preview = engine
        .push_preview(dir, &SyncConfig::default(), "origin")
        .await
        .unwrap();
    let mut push = json!({"kind":"push", "tags":"none", "target":preview.target});
    assert_eq!(json!(preview)["sensitivePaths"], json!([".env"]));
    assert!(action(dir, push.clone()).await.is_err());
    assert_eq!(
        git(remote.path(), &["rev-list", "--count", "HEAD"]).await,
        "1"
    );
    push["confirmed"] = json!(true);
    git(remote.path(), &["update-ref", "-d", "refs/heads/main"]).await;
    assert!(action(dir, push).await.is_err());
    let preview = engine
        .push_preview(dir, &SyncConfig::default(), "origin")
        .await
        .unwrap();
    action(
        dir,
        json!({"kind":"push","tags":"none","target":preview.target,"confirmed":true}),
    )
    .await
    .unwrap();
    assert_eq!(
        git(remote.path(), &["rev-list", "--count", "HEAD"]).await,
        "3"
    );
}

#[tokio::test]
async fn backup_push_does_not_replace_the_upstream_and_updates_follow_the_real_branch() {
    let tmp = init().await;
    let dir = tmp.path();
    let remote = tempfile::tempdir().unwrap();
    let backup = tempfile::tempdir().unwrap();
    for (name, root) in [("primary", remote.path()), ("origin", backup.path())] {
        git(root, &["init", "--bare", "-b", "trunk"]).await;
        action(dir, json!({"kind":"remote","name":name,"url":root}))
            .await
            .unwrap();
    }
    git(dir, &["push", "-u", "primary", "main:trunk"]).await;
    let engine = GitSyncEngine::new(Arc::new(InMemorySecretStore::default()));
    let cfg = SyncConfig::default();
    let preview = engine.push_preview(dir, &cfg, "origin").await.unwrap();
    action(
        dir,
        json!({"kind":"push","target":preview.target,"tags":"none"}),
    )
    .await
    .unwrap();
    assert_eq!(
        git(dir, &["rev-parse", "--abbrev-ref", "@{u}"]).await,
        "primary/trunk"
    );
    let overview_before = overview(dir).await.unwrap();
    assert_eq!(overview_before.default_remote.as_deref(), Some("primary"));
    assert_eq!(overview_before.tree.ahead, 0);
    let peer = tempfile::tempdir().unwrap();
    git(
        peer.path(),
        &["clone", remote.path().to_str().unwrap(), "."],
    )
    .await;
    fs::write(peer.path().join("11.md"), "from upstream").unwrap();
    git(peer.path(), &["add", "11.md"]).await;
    git(
        peer.path(),
        &[
            "-c",
            "user.name=Lab",
            "-c",
            "user.email=test@example.com",
            "commit",
            "-m",
            "incoming",
        ],
    )
    .await;
    git(peer.path(), &["push"]).await;
    action(dir, json!({"kind":"fetch","remote":"primary"}))
        .await
        .unwrap();
    assert_eq!(overview(dir).await.unwrap().tree.behind, 1);
    assert!(!dir.join("11.md").exists());
    action(dir, json!({"kind":"pull","remote":"primary"}))
        .await
        .unwrap();
    assert_eq!(
        fs::read_to_string(dir.join("11.md")).unwrap(),
        "from upstream"
    );
    assert_eq!(overview(dir).await.unwrap().tree.behind, 0);
    let next = engine.push_preview(dir, &cfg, "primary").await.unwrap();
    assert!(next.commits.is_empty());
    fs::write(dir.join("11.md"), "back").unwrap();
    git(dir, &["commit", "-am", "update"]).await;
    let preview = engine.push_preview(dir, &cfg, "primary").await.unwrap();
    assert_eq!(preview.commits.len(), 1);
    action(
        dir,
        json!({"kind":"push","target":preview.target,"tags":"none"}),
    )
    .await
    .unwrap();
    assert_eq!(git(remote.path(), &["show", "trunk:11.md"]).await, "back");
}

async fn integrate(dir: &Path, method: &str, source: Value) -> Result<()> {
    let tree = working_tree(dir).await?;
    action(dir, json!({"kind":"integrate", "head":tree.head, "branch":tree.branch, "method":method, "source":source})).await
}

async fn diverge(dir: &Path, same_file: bool) {
    git(dir, &["config", "core.autocrlf", "false"]).await;
    git(dir, &["switch", "-c", "feature"]).await;
    let other = if same_file {
        "compose.yml"
    } else {
        "other.yml"
    };
    fs::write(dir.join(other), "feature\n").unwrap();
    git(dir, &["add", other]).await;
    git(dir, &["commit", "-m", "feature change"]).await;
    git(dir, &["switch", "main"]).await;
    fs::write(dir.join("compose.yml"), "local\n").unwrap();
    git(dir, &["commit", "-am", "local change"]).await;
}

fn feature() -> Value {
    json!({"kind":"local","name":"feature"})
}

#[tokio::test]
async fn log_browses_refs_filters_and_merge_parents_without_switching_branches() {
    let tmp = init().await;
    let dir = tmp.path();
    git(dir, &["tag", "v1"]).await;
    diverge(dir, false).await;
    git(dir, &["update-ref", "refs/remotes/team/next", "feature"]).await;
    let original = git(dir, &["rev-parse", "HEAD"]).await;
    let feature_tip = git(dir, &["rev-parse", "feature"]).await;
    let query = |data| serde_json::from_value::<LogQuery>(data).unwrap();
    let all = log_page(dir, query(json!({}))).await.unwrap();
    assert_eq!(all.rows.len(), 3);
    assert!(all.next.is_none());
    assert_eq!(overview(dir).await.unwrap().tags, ["v1"]);
    for name in [
        "refs/heads/feature",
        "refs/remotes/team/next",
        "refs/tags/v1",
        "HEAD",
    ] {
        let page = log_page(dir, query(json!({"reference":name})))
            .await
            .unwrap();
        assert_eq!(page.rows.len(), if name == "refs/tags/v1" { 1 } else { 2 });
    }
    for name in [
        "--all",
        "HEAD~1",
        "refs/heads/main..feature",
        "refs/heads/feature^",
    ] {
        assert!(log_page(dir, query(json!({"reference":name})))
            .await
            .is_err());
    }
    for filter in [
        json!({"text":"FEATURE"}),
        json!({"text":"^feat.*change$", "regex":true}),
        json!({"text":&feature_tip[..10]}),
        json!({"author":"test", "days":1, "path":"other.yml"}),
    ] {
        let page = log_page(dir, query(filter)).await.unwrap();
        assert_eq!(page.rows.len(), 1);
        assert_eq!(page.rows[0].hash, feature_tip);
    }
    for filter in [
        json!({"text":"FEATURE","matchCase":true}),
        json!({"path":"*.yml"}),
        json!({"author":"nobody"}),
    ] {
        assert!(log_page(dir, query(filter)).await.unwrap().rows.is_empty());
    }
    assert!(log_page(dir, query(json!({"text":"[","regex":true})))
        .await
        .is_err());
    assert_eq!(git(dir, &["rev-parse", "HEAD"]).await, original);
    assert_eq!(git(dir, &["branch", "--show-current"]).await, "main");
    integrate(dir, "merge", feature()).await.unwrap();
    let merged = log_page(dir, query(json!({}))).await.unwrap();
    assert_eq!(merged.rows[0].parents, [original, feature_tip]);
    assert_eq!(merged.rows[0].subject, "Merge feature into main");
    let changes = GitRange {
        head: merged.rows[0].hash.clone(),
        base: None,
    }
    .changes(dir)
    .await
    .unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].path, "other.yml");
}

#[tokio::test]
async fn integration_clean_divergence_merges_or_replays_local_commits() {
    for method in ["merge", "rebase"] {
        let tmp = init().await;
        let dir = tmp.path();
        diverge(dir, false).await;
        let refusal = integrate(dir, "fastForward", feature())
            .await
            .unwrap_err()
            .to_string();
        assert!(refusal.contains("已分叉"), "{refusal}");
        assert!(!refusal.contains("无效参数"), "{refusal}");
        assert!(refusal.contains("合并") && refusal.contains("变基"));
        integrate(dir, method, feature()).await.unwrap();
        assert_eq!(
            git(dir, &["rev-list", "--count", "HEAD"]).await,
            if method == "merge" { "4" } else { "3" }
        );
        assert_eq!(git(dir, &["branch", "--show-current"]).await, "main");
        assert!(dir.join("other.yml").is_file());
        assert_eq!(
            fs::read_to_string(dir.join("compose.yml")).unwrap(),
            "local\n"
        );
        assert!(git(dir, &["status", "--porcelain"]).await.is_empty());
    }
}

async fn operation_action(dir: &Path, step: &str) -> Value {
    let state = json!(overview(dir).await.unwrap());
    json!({"kind":"sequence","token":state["operation"]["token"],"step":step})
}

async fn file_action(dir: &Path, path: &str, choice: &str) -> Value {
    let file = json!(conflict_file(dir, path).await.unwrap());
    json!({"kind":"resolve","path":path,"version":file["version"],"choice":choice})
}

#[tokio::test]
async fn integration_conflict_sides_remain_consistent_during_rebase_and_merge() {
    for method in ["merge", "rebase"] {
        for (choice, expected) in [("mine", "local"), ("theirs", "feature")] {
            let tmp = init().await;
            let dir = tmp.path();
            diverge(dir, true).await;
            integrate(dir, method, feature()).await.unwrap();
            let state = json!(overview(dir).await.unwrap());
            assert_eq!(state["operation"]["kind"], method);
            assert_eq!(state["operation"]["branch"], "main");
            assert_eq!(state["hasConflicts"], true);
            let stale = operation_action(dir, "continue").await;
            assert!(action(dir, stale.clone()).await.is_err());
            assert!(
                action(dir, json!({"kind":"switch","branch":"main","create":false}))
                    .await
                    .is_err()
            );
            let file = json!(conflict_file(dir, "compose.yml").await.unwrap());
            assert_eq!(file["mine"], "local\n");
            assert_eq!(file["theirs"], "feature\n");
            assert_eq!(file["base"], "initial");
            assert_eq!(file["reversed"], method == "rebase");
            action(dir, file_action(dir, "compose.yml", choice).await)
                .await
                .unwrap();
            assert!(!working_tree(dir).await.unwrap().has_conflicts);
            assert!(action(dir, stale).await.is_err());
            action(dir, operation_action(dir, "continue").await)
                .await
                .unwrap();
            assert!(overview(dir).await.unwrap().operation.is_none());
            assert_eq!(git(dir, &["show", "HEAD:compose.yml"]).await, expected);
            assert_eq!(git(dir, &["branch", "--show-current"]).await, "main");
        }
    }
}

#[tokio::test]
async fn integration_edited_file_rejects_markers_stale_paths_and_only_stages_that_file() {
    let tmp = init().await;
    let dir = tmp.path();
    diverge(dir, true).await;
    integrate(dir, "merge", feature()).await.unwrap();
    assert!(conflict_file(dir, "../compose.yml").await.is_err());
    assert!(conflict_file(dir, ".git/config").await.is_err());
    let mut request = file_action(dir, "compose.yml", "edited").await;
    request["content"] = json!("<<<<<<< HEAD\nlocal\n=======\nfeature\n>>>>>>> feature\n");
    assert!(action(dir, request.clone()).await.is_err());
    request["content"] = json!("local\n>>>>>>>>>\tfeature\n");
    assert!(action(dir, request.clone()).await.is_err());
    fs::write(dir.join("compose.yml"), "external edit\r\n").unwrap();
    request["content"] = json!("merged\n");
    assert!(action(dir, request.clone()).await.is_err());
    assert_eq!(
        fs::read_to_string(dir.join("compose.yml")).unwrap(),
        "external edit\r\n"
    );
    request["version"] = file_action(dir, "compose.yml", "edited").await["version"].clone();
    fs::write(dir.join("new.txt"), "untracked").unwrap();
    action(dir, request).await.unwrap();
    assert_eq!(
        fs::read_to_string(dir.join("compose.yml")).unwrap(),
        "merged\r\n"
    );
    action(dir, operation_action(dir, "continue").await)
        .await
        .unwrap();
    assert_eq!(git(dir, &["show", "HEAD:compose.yml"]).await, "merged");
    assert_eq!(git(dir, &["status", "--porcelain"]).await, "?? new.txt");
}

#[tokio::test]
async fn integration_abort_and_rebase_skip_restore_expected_commits() {
    for (method, step) in [("merge", "abort"), ("rebase", "abort"), ("rebase", "skip")] {
        let tmp = init().await;
        let dir = tmp.path();
        diverge(dir, true).await;
        let original = git(dir, &["rev-parse", "HEAD"]).await;
        integrate(dir, method, feature()).await.unwrap();
        if method == "merge" {
            assert!(action(dir, operation_action(dir, "skip").await)
                .await
                .is_err());
        }
        action(dir, operation_action(dir, step).await)
            .await
            .unwrap();
        let expected = if step == "skip" {
            git(dir, &["rev-parse", "feature"]).await
        } else {
            original
        };
        assert_eq!(git(dir, &["rev-parse", "HEAD"]).await, expected);
        assert!(overview(dir).await.unwrap().operation.is_none());
        assert!(git(dir, &["status", "--porcelain"]).await.is_empty());
    }
}

#[tokio::test]
async fn integration_delete_conflict_requires_confirmation_and_supports_keep() {
    for choice in ["mine", "theirs"] {
        let tmp = init().await;
        let dir = tmp.path();
        git(dir, &["switch", "-c", "feature"]).await;
        fs::remove_file(dir.join("compose.yml")).unwrap();
        git(dir, &["commit", "-am", "remove"]).await;
        git(dir, &["switch", "main"]).await;
        fs::write(dir.join("compose.yml"), "local").unwrap();
        git(dir, &["commit", "-am", "local edit"]).await;
        integrate(dir, "merge", feature()).await.unwrap();
        let mut request = file_action(dir, "compose.yml", choice).await;
        if choice == "theirs" {
            assert!(action(dir, request.clone()).await.is_err());
            assert!(dir.join("compose.yml").is_file());
            request["confirmed"] = json!(true);
        }
        action(dir, request).await.unwrap();
        action(dir, operation_action(dir, "continue").await)
            .await
            .unwrap();
        assert_eq!(dir.join("compose.yml").exists(), choice == "mine");
    }
}

#[tokio::test]
async fn integration_pull_from_named_upstream_and_remote_branch_use_selected_strategy() {
    for (source, method) in [
        (json!({"kind":"pull","name":"origin"}), "merge"),
        (json!({"kind":"pull","name":"origin"}), "rebase"),
        (
            json!({"kind":"remote","name":"origin/trunk"}),
            "mergeCommit",
        ),
    ] {
        let tmp = init().await;
        let dir = tmp.path();
        diverge(dir, false).await;
        let remote = tempfile::tempdir().unwrap();
        git(remote.path(), &["init", "--bare", "-b", "trunk"]).await;
        action(
            dir,
            json!({"kind":"remote","name":"origin","url":remote.path()}),
        )
        .await
        .unwrap();
        git(dir, &["push", "origin", "feature:trunk"]).await;
        git(dir, &["branch", "--set-upstream-to=origin/trunk", "main"]).await;
        assert_eq!(overview(dir).await.unwrap().tree.behind, 1);
        integrate(dir, method, source).await.unwrap();
        let state = overview(dir).await.unwrap();
        assert_eq!(state.tree.behind, 0);
        assert_eq!(state.tree.upstream.as_deref(), Some("origin/trunk"));
        assert_eq!(state.tree.ahead, if method == "rebase" { 1 } else { 2 });
        if method != "rebase" {
            let subject = git(dir, &["log", "-1", "--format=%s"]).await;
            assert_eq!(subject, "Merge origin/trunk into main");
        }
        assert!(dir.join("other.yml").is_file());
    }
}

#[tokio::test]
async fn integration_never_replays_dirty_files_stale_branch_or_injected_revisions() {
    let tmp = init().await;
    let dir = tmp.path();
    diverge(dir, false).await;
    for bad in ["main", "--abort", "feature~1", "../main", "missing"] {
        assert!(integrate(dir, "merge", json!({"kind":"local","name":bad}))
            .await
            .is_err());
    }
    assert!(action(dir,json!({"kind":"integrate","source":feature(),"method":"rebase","branch":"main","head":"outdated"})).await.is_err());
    fs::write(dir.join("compose.yml"), "preserve").unwrap();
    for method in ["merge", "rebase"] {
        assert!(integrate(dir, method, feature()).await.is_err());
        assert_eq!(
            fs::read_to_string(dir.join("compose.yml")).unwrap(),
            "preserve"
        );
    }
}

#[tokio::test]
async fn integration_private_and_binary_conflicts_are_not_previewed() {
    let tmp = init().await;
    let dir = tmp.path();
    git(dir, &["switch", "-c", "feature"]).await;
    for branch in ["feature", "main"] {
        if branch == "main" {
            git(dir, &["switch", "main"]).await;
        }
        fs::write(dir.join("asset.bin"), format!("binary\0{branch}")).unwrap();
        fs::write(dir.join(".env"), format!("DUMMY_TEST={branch}")).unwrap();
        git(dir, &["add", "--force", "--", "asset.bin", ".env"]).await;
        git(dir, &["commit", "-m", branch]).await;
    }
    integrate(dir, "merge", feature()).await.unwrap();
    for path in [".env", "asset.bin"] {
        let file = json!(conflict_file(dir, path).await.unwrap());
        assert!(file["mine"].is_null() && file["theirs"].is_null() && file["result"].is_null());
        let mut request = file_action(dir, path, "mine").await;
        if path == ".env" {
            assert!(action(dir, request.clone()).await.is_err());
            request["confirmed"] = json!(true);
        }
        action(dir, request).await.unwrap();
    }
    action(dir, operation_action(dir, "continue").await)
        .await
        .unwrap();
    assert_eq!(fs::read(dir.join("asset.bin")).unwrap(), b"binary\0main");
}

#[tokio::test]
async fn integration_rebase_survives_several_conflicting_commits() {
    let tmp = init().await;
    let dir = tmp.path();
    diverge(dir, true).await;
    fs::write(dir.join("compose.yml"), "second edit\n").unwrap();
    git(dir, &["commit", "-am", "second"]).await;
    integrate(dir, "rebase", feature()).await.unwrap();
    for i in 1..=2 {
        let op = json!(overview(dir).await.unwrap())["operation"].clone();
        assert_eq!(op["current"], i);
        assert_eq!(op["total"], 2);
        let mut edit = file_action(dir, "compose.yml", "edited").await;
        edit["content"] = json!(format!("result {i}\n"));
        action(dir, edit).await.unwrap();
        action(dir, operation_action(dir, "continue").await)
            .await
            .unwrap();
    }
    assert!(overview(dir).await.unwrap().operation.is_none());
    assert_eq!(git(dir, &["show", "HEAD:compose.yml"]).await, "result 2");
}

#[tokio::test]
async fn integration_protects_local_ignored_data_against_target_tree() {
    let tmp = init().await;
    let dir = tmp.path();
    git(dir, &["switch", "-c", "feature"]).await;
    let path = dir.join("cache/config");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "incoming").unwrap();
    git(dir, &["add", "-f", "cache/config"]).await;
    git(dir, &["commit", "-m", "track config"]).await;
    git(dir, &["switch", "main"]).await;
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "keep local").unwrap();
    let head = git(dir, &["rev-parse", "HEAD"]).await;
    for method in ["merge", "fastForward", "rebase"] {
        assert!(integrate(dir, method, feature()).await.is_err(), "{method}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "keep local");
        assert_eq!(git(dir, &["rev-parse", "HEAD"]).await, head);
    }
}

#[tokio::test]
async fn integration_first_pull_accepts_fast_forward_only_on_an_unborn_branch() {
    let remote = init().await;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    action(dir, json!({"kind":"init"})).await.unwrap();
    action(
        dir,
        json!({"kind":"remote","name":"origin","url":remote.path()}),
    )
    .await
    .unwrap();
    let source = json!({"kind":"pull","name":"origin"});
    for mode in ["merge", "rebase"] {
        assert!(integrate(dir, mode, source.clone()).await.is_err());
    }
    // 本地已生成 .gitignore，首次拉取也要保护它。
    let rules = fs::read(dir.join(".gitignore")).unwrap();
    assert!(integrate(dir, "fastForward", source.clone()).await.is_err());
    assert_eq!(fs::read(dir.join(".gitignore")).unwrap(), rules);
    git(remote.path(), &["rm", "--cached", ".gitignore"]).await;
    git(remote.path(), &["commit", "-m", "keep rules local"]).await;
    integrate(dir, "fastForward", source).await.unwrap();
    assert_eq!(
        git(dir, &["rev-parse", "HEAD"]).await,
        git(remote.path(), &["rev-parse", "main"]).await
    );
    assert_eq!(
        fs::read_to_string(dir.join("compose.yml")).unwrap(),
        "initial"
    );
}

async fn rule(dir: &Path, path: &str, mode: IgnoreMode) -> Result<()> {
    let plan = ignore_plan(dir, path, mode).await?;
    action(dir, json!({"kind":"ignore","plan":plan})).await
}

#[tokio::test]
async fn protected_files_require_individual_confirmation_to_add_and_commit() {
    let tmp = init().await;
    let dir = tmp.path();
    fs::write(dir.join(".env"), "DUMMY=lab").unwrap();
    let add =
        |confirmed| json!({"kind":"forceAdd","path":".env","ignored":false,"confirmed":confirmed});
    assert!(action(dir, add(false)).await.is_err());
    action(dir, add(true)).await.unwrap();
    let commit = |confirmed| json!({"kind":"commit","files":[{"path":".env","status":"A","confirmed":confirmed}],"message":"lab"});
    assert!(action(dir, commit(false)).await.is_err());
    assert!(diff(dir, ".env").await.is_err());
    action(dir, commit(true)).await.unwrap();
    action(dir, json!({"kind":"untrack","path":".env"}))
        .await
        .unwrap();
    assert!(working_tree(dir).await.unwrap().changes[0].untracking);
    rule(dir, ".env", IgnoreMode::Shared).await.unwrap();
    assert!(dir.join(".env").is_file());
}

#[tokio::test]
async fn nested_rules_and_stale_plans_never_clobber_edits() {
    let tmp = init().await;
    let dir = tmp.path();
    fs::create_dir(dir.join("app")).unwrap();
    fs::write(dir.join("app/.gitignore"), "*.log\n").unwrap();
    fs::write(dir.join("app/test.log"), "log").unwrap();
    let plan = ignore_plan(dir, "app/test.log", IgnoreMode::Unignore)
        .await
        .unwrap();
    let data = json!({"kind":"ignore","plan":plan});
    assert_eq!(data["plan"]["file"], "app/.gitignore");
    fs::write(dir.join("app/.gitignore"), "*.log\n# custom").unwrap();
    assert!(action(dir, data).await.is_err());
    rule(dir, "app/test.log", IgnoreMode::Unignore)
        .await
        .unwrap();
    assert_eq!(
        fs::read_to_string(dir.join("app/.gitignore")).unwrap(),
        "*.log\n# custom\n!/test.log\n"
    );
}

#[tokio::test]
async fn unignore_env_changes_just_one_application_without_staging_secrets() {
    let tmp = init().await;
    let dir = tmp.path();
    let custom = "# keep existing rules\r\n.env\r\n.env.*\r\n!.env.example\r\n";
    fs::write(dir.join(".gitignore"), custom).unwrap();
    for name in ["db", "other"] {
        fs::create_dir(dir.join(name)).unwrap();
        fs::write(dir.join(name).join(".env"), "DUMMY=lab").unwrap();
    }
    let file = "db/.env";
    let plan = ignore_plan(dir, file, IgnoreMode::Unignore).await.unwrap();
    assert!(plan.sensitive);
    assert_eq!(plan.rules, ["!/db/.env"]);
    let change = json!({"kind":"ignore","plan":plan});
    action(dir, change.clone()).await.unwrap();
    assert!(action(dir, change).await.is_err());
    assert_eq!(
        fs::read_to_string(dir.join(".gitignore")).unwrap(),
        format!("{custom}!/db/.env\r\n")
    );
    assert!(working_tree(dir)
        .await
        .unwrap()
        .ignored
        .contains(&"other/.env".into()));
    assert_eq!(
        git(dir, &["status", "--short", "--", file]).await,
        "?? db/.env"
    );
    assert!(action(dir, json!({"kind":"track","paths":[file]}))
        .await
        .is_err());
    assert!(diff(dir, file).await.is_err());
    rule(dir, file, IgnoreMode::Shared).await.unwrap();
    assert_eq!(fs::read_to_string(dir.join(".gitignore")).unwrap(), custom);
    assert_eq!(git(dir, &["diff", "--cached", "--name-only"]).await, "");
}

#[tokio::test]
async fn ignore_local_and_shared_rules_are_reversible_literal_and_preserve_siblings() {
    let tmp = init().await;
    let dir = tmp.path();
    fs::create_dir_all(dir.join("cache/folder")).unwrap();
    for path in [
        "cache/folder/a [1].txt",
        "cache/folder/a 1.txt",
        "cache/sibling",
        "11.md",
    ] {
        fs::write(dir.join(path), "test").unwrap();
    }
    rule(dir, "cache/folder/a [1].txt", IgnoreMode::Unignore)
        .await
        .unwrap();
    assert_eq!(
        git(
            dir,
            &["ls-files", "--others", "--exclude-standard", "--", "cache"]
        )
        .await,
        "cache/folder/a [1].txt"
    );
    let shared = fs::read(dir.join(".gitignore")).unwrap();
    rule(dir, "11.md", IgnoreMode::Local).await.unwrap();
    assert!(working_tree(dir)
        .await
        .unwrap()
        .ignored
        .contains(&"11.md".into()));
    rule(dir, "11.md", IgnoreMode::Unignore).await.unwrap();
    assert_eq!(fs::read(dir.join(".gitignore")).unwrap(), shared);
    assert_eq!(
        git(dir, &["status", "--short", "--", "11.md"]).await,
        "?? 11.md"
    );
    for path in [
        "../test",
        ".git/config",
        "compose.yml",
        "11.md\n*.key",
        ".gitignore",
    ] {
        assert!(rule(dir, path, IgnoreMode::Shared).await.is_err());
    }
}

#[tokio::test]
async fn force_add_keeps_rules_and_rollback_returns_to_ignored() {
    let tmp = init().await;
    let dir = tmp.path();
    fs::create_dir(dir.join("cache")).unwrap();
    let file = "cache/11.md";
    fs::write(dir.join(file), "keep").unwrap();
    let force = json!({"kind":"forceAdd","path":file,"ignored":true,"confirmed":true});
    action(dir, force.clone()).await.unwrap();
    assert!(action(dir, force).await.is_err());
    assert_eq!(git(dir, &["diff", "--cached", "--name-only"]).await, file);
    action(dir, json!({"kind":"untrack","path":file}))
        .await
        .unwrap();
    assert_eq!(git(dir, &["status", "--short"]).await, "");
    assert_eq!(fs::read_to_string(dir.join(file)).unwrap(), "keep");
}

#[tokio::test]
async fn explicit_tracking_and_untracking_preserve_local_files_and_other_staged_changes() {
    let tmp = init().await;
    let dir = tmp.path();
    let path = "项目/示例 [1].md";
    fs::create_dir(dir.join("项目")).unwrap();
    fs::write(dir.join(path), "a").unwrap();
    let track = || json!({"kind":"track","paths":[path]});
    let untrack = || json!({"kind":"untrack","path":path});
    action(dir, track()).await.unwrap();
    assert_eq!(working_tree(dir).await.unwrap().changes[0].status, "A");
    action(dir, untrack()).await.unwrap();
    assert_eq!(working_tree(dir).await.unwrap().changes[0].status, "?");
    action(dir, track()).await.unwrap();
    fs::write(dir.join(path), "edited").unwrap();
    action(
        dir,
        json!({"kind":"commit","message":"add","files":[{"path":path,"status":"AM"}]}),
    )
    .await
    .unwrap();
    assert_eq!(git(dir, &["show", &format!("HEAD:{path}")]).await, "edited");
    action(dir, untrack()).await.unwrap();
    let tree = working_tree(dir).await.unwrap();
    assert_eq!(
        tree.changes.len(),
        1,
        "a cached deletion must not also appear as an untracked row"
    );
    assert!(diff(dir, path).await.unwrap().contains("-edited"));
    action(dir, track()).await.unwrap();
    assert!(working_tree(dir).await.unwrap().changes.is_empty());
    action(dir, untrack()).await.unwrap();
    fs::write(dir.join("other.md"), "other").unwrap();
    git(dir, &["add", "other.md"]).await;
    fs::write(dir.join("compose.yml"), "updated").unwrap();
    action(
        dir,
        json!({"kind":"commit","message":"stop tracking","files":[
            {"path":path,"status":"D","untracking":true},
            {"path":"compose.yml","status":"M"}
        ]}),
    )
    .await
    .unwrap();
    assert_eq!(
        git(dir, &["ls-tree", "--name-only", "HEAD"]).await,
        ".gitignore\ncompose.yml"
    );
    assert_eq!(git(dir, &["show", "HEAD:compose.yml"]).await, "updated");
    assert_eq!(
        git(dir, &["diff", "--cached", "--name-only"]).await,
        "other.md"
    );
    assert_eq!(fs::read_to_string(dir.join(path)).unwrap(), "edited");
    assert!(working_tree(dir)
        .await
        .unwrap()
        .changes
        .iter()
        .any(|c| c.path == path && c.status == "?"));
}

#[tokio::test]
async fn untrack_new_file_after_edit_without_losing_local_edits() {
    let tmp = init().await;
    let dir = tmp.path();
    fs::write(dir.join("new.md"), "").unwrap();
    action(dir, json!({"kind":"track","paths":["new.md"]}))
        .await
        .unwrap();
    fs::write(dir.join("new.md"), "typed later").unwrap();
    action(dir, json!({"kind":"untrack","path":"new.md"}))
        .await
        .unwrap();
    assert_eq!(git(dir, &["status", "--short"]).await, "?? new.md");
    assert_eq!(
        fs::read_to_string(dir.join("new.md")).unwrap(),
        "typed later"
    );
}

#[tokio::test]
async fn tracking_before_first_commit_and_mixed_reset_require_a_fresh_selection() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    action(dir, json!({"kind":"init"})).await.unwrap();
    fs::write(dir.join("first.md"), "a").unwrap();
    let track = |path: &str| json!({"kind":"track","paths":[path]});
    let commit =
        |path: &str| json!({"kind":"commit","message":"new","files":[{"path":path,"status":"A"}]});
    action(dir, track("first.md")).await.unwrap();
    action(dir, json!({"kind":"untrack","path":"first.md"}))
        .await
        .unwrap();
    assert!(action(dir, commit("first.md")).await.is_err());
    action(dir, track("first.md")).await.unwrap();
    action(dir, commit("first.md")).await.unwrap();
    let first = git(dir, &["rev-parse", "HEAD"]).await;
    fs::write(dir.join("second.md"), "b").unwrap();
    action(dir, track("second.md")).await.unwrap();
    action(dir, commit("second.md")).await.unwrap();
    let head = git(dir, &["rev-parse", "HEAD"]).await;
    action(
        dir,
        json!({"kind":"reset","branch":"main","head":head,"commit":first,"mode":"mixed"}),
    )
    .await
    .unwrap();
    assert!(action(dir, commit("second.md")).await.is_err());
    assert_eq!(git(dir, &["rev-parse", "HEAD"]).await, first);
    assert_eq!(
        git(dir, &["status", "--short", "--", "second.md"]).await,
        "?? second.md"
    );
    assert_eq!(fs::read_to_string(dir.join("second.md")).unwrap(), "b");
    action(
        dir,
        json!({"kind":"commit","message":"added again","files":[{"path":"second.md","status":"?"}]}),
    )
    .await
    .unwrap();
    assert_eq!(git(dir, &["show", "HEAD:second.md"]).await, "b");
}

#[tokio::test]
async fn stale_edit_must_not_commit_an_untracking_or_stage_other_files() {
    let tmp = init().await;
    let dir = tmp.path();
    let before = git(dir, &["rev-parse", "HEAD"]).await;
    fs::write(dir.join("11.md"), "").unwrap();
    fs::write(dir.join("compose.yml"), "edited").unwrap();
    let stale = json!({"kind":"commit","message":"edit","files":[
        {"path":"11.md","status":"?"},{"path":"compose.yml","status":"M"}
    ]});
    action(dir, json!({"kind":"untrack","path":"compose.yml"}))
        .await
        .unwrap();
    assert!(action(dir, stale).await.is_err());
    assert_eq!(git(dir, &["rev-parse", "HEAD"]).await, before);
    assert_eq!(
        git(dir, &["status", "--short", "--", "11.md"]).await,
        "?? 11.md"
    );
    assert_eq!(
        fs::read_to_string(dir.join("compose.yml")).unwrap(),
        "edited"
    );
}

#[tokio::test]
async fn idea_checked_unversioned_files_join_only_the_selected_commit() {
    let tmp = init().await;
    let dir = tmp.path();
    for path in ["11.md", "留在本地.md", "already-staged.md", "private.key"] {
        fs::write(dir.join(path), "").unwrap();
    }
    git(dir, &["add", "already-staged.md"]).await;
    fs::write(dir.join("compose.yml"), "updated").unwrap();
    let submit = |new: &[&str]| {
        let mut files = vec![json!({"path":"compose.yml","status":"M"})];
        files.extend(new.iter().map(|path| json!({"path":path,"status":"?"})));
        json!({"kind":"commit","message":"Add 11.md","files":files})
    };
    for invalid in ["private.key", "missing", ":(glob)*", "compose.yml"] {
        assert!(action(dir, submit(&["11.md", invalid])).await.is_err());
        assert_eq!(
            git(dir, &["status", "--short", "--", "11.md"]).await,
            "?? 11.md"
        );
    }
    assert!(diff(dir, "11.md").await.unwrap().contains("空文件"));
    action(dir, submit(&["11.md"])).await.unwrap();
    assert_eq!(
        git(
            dir,
            &["show", "--format=", "--name-status", "--no-renames", "HEAD"]
        )
        .await,
        "A\t11.md\nM\tcompose.yml"
    );
    assert_eq!(
        git(dir, &["diff", "--cached", "--name-only"]).await,
        "already-staged.md"
    );
    assert!(working_tree(dir)
        .await
        .unwrap()
        .changes
        .iter()
        .any(|f| f.path == "留在本地.md" && f.status == "?"));
}

#[tokio::test]
async fn only_checked_red_file_can_be_the_first_commit_and_amend_keeps_other_staging() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    action(dir, json!({"kind":"init"})).await.unwrap();
    fs::write(dir.join("11.md"), "").unwrap();
    action(
        dir,
        json!({"kind":"commit", "message":"first", "files":[{"path":"11.md","status":"?"}]}),
    )
    .await
    .unwrap();
    let head = git(dir, &["rev-parse", "HEAD"]).await;
    git(dir, &["add", ".gitignore"]).await;
    let amend = json!({"kind":"commit","message":"new title\n\nbody","files":[],"amend":head});
    action(dir, amend.clone()).await.unwrap();
    assert!(action(dir, amend).await.is_err());
    assert_eq!(
        git(dir, &["log", "-1", "--format=%B"]).await,
        "new title\n\nbody"
    );
    assert_eq!(git(dir, &["rev-list", "--count", "HEAD"]).await, "1");
    assert_eq!(git(dir, &["ls-tree", "--name-only", "HEAD"]).await, "11.md");
    let state = overview(dir).await.unwrap();
    assert_eq!(state.last_message.as_deref(), Some("new title\n\nbody"));
    fs::write(dir.join("11.md"), "updated").unwrap();
    action(
        dir,
        json!({"kind":"commit","message":"edited","files":[{"path":"11.md","status":"M"}],"amend":state.tree.head}),
    )
    .await
    .unwrap();
    assert_eq!(git(dir, &["show", "HEAD:11.md"]).await, "updated");
    assert_eq!(git(dir, &["rev-list", "--count", "HEAD"]).await, "1");
    assert_eq!(
        git(dir, &["diff", "--cached", "--name-only"]).await,
        ".gitignore"
    );
}

#[tokio::test]
async fn rollback_restores_only_checked_edits_and_preserves_new_and_untracked_files() {
    let tmp = init().await;
    let dir = tmp.path();
    let head = git(dir, &["rev-parse", "HEAD"]).await;
    fs::write(dir.join("compose.yml"), "modified").unwrap();
    fs::write(dir.join("11.md"), "initial").unwrap();
    git(dir, &["add", "11.md"]).await;
    fs::write(dir.join("11.md"), "typed after adding").unwrap();
    fs::write(dir.join("draft.md"), "draft").unwrap();
    let rollback = |path: &str, status: &str| json!({"kind":"rollback","head":head,"files":[{"path":"compose.yml","status":"M"},{"path":path,"status":status}]});
    for (path, status) in [
        ("draft.md", "?"),
        ("11.md", "M"),
        (".env", "M"),
        ("../x", "M"),
    ] {
        assert!(action(dir, rollback(path, status)).await.is_err());
        assert_eq!(
            fs::read_to_string(dir.join("compose.yml")).unwrap(),
            "modified"
        );
    }
    action(dir, rollback("11.md", "AM")).await.unwrap();
    assert_eq!(
        fs::read_to_string(dir.join("compose.yml")).unwrap(),
        "initial"
    );
    assert_eq!(
        fs::read_to_string(dir.join("11.md")).unwrap(),
        "typed after adding"
    );
    assert_eq!(
        git(dir, &["status", "--short"]).await,
        "?? 11.md\n?? draft.md"
    );
    fs::write(dir.join("compose.yml"), "keep this").unwrap();
    action(dir, json!({"kind":"untrack","path":"compose.yml"}))
        .await
        .unwrap();
    action(dir,json!({"kind":"rollback","head":head,"files":[{"path":"compose.yml","status":"D","untracking":true}]})).await.unwrap();
    assert_eq!(
        fs::read_to_string(dir.join("compose.yml")).unwrap(),
        "keep this"
    );
    assert_eq!(git(dir, &["diff", "--name-only"]).await, "compose.yml");
}

#[tokio::test]
async fn tracking_rejects_private_ignored_or_non_literal_paths_as_a_batch() {
    let tmp = init().await;
    let dir = tmp.path();
    fs::create_dir(dir.join("cache")).unwrap();
    for path in ["ok.txt", ".env", "secret.key", "cache/tmp"] {
        fs::write(dir.join(path), "a").unwrap();
    }
    for path in [
        ".env",
        "secret.key",
        "cache/tmp",
        "../ok.txt",
        ":(glob)*",
        ".git/config",
        "cache",
    ] {
        assert!(action(dir, json!({"kind":"track","paths":["ok.txt",path]}))
            .await
            .is_err());
        assert!(action(dir, json!({"kind":"untrack","path":path}))
            .await
            .is_err());
    }
    assert_eq!(git(dir, &["diff", "--cached", "--name-only"]).await, "");
}

#[tokio::test]
async fn reset_modes_verify_head_and_preserve_the_expected_index_and_files() {
    let tmp = init().await;
    let dir = tmp.path();
    let first = git(dir, &["rev-parse", "HEAD"]).await;
    fs::write(dir.join("compose.yml"), "second").unwrap();
    git(dir, &["commit", "-am", "second"]).await;
    let head = git(dir, &["rev-parse", "HEAD"]).await;
    let reset =
        |mode: &str| json!({"kind":"reset","branch":"main","head":head,"commit":first,"mode":mode});
    for (field, value) in [
        ("head", first.as_str()),
        ("branch", "another"),
        ("commit", "HEAD~1"),
        ("commit", "--hard"),
    ] {
        let mut stale = reset("hard");
        stale[field] = json!(value);
        assert!(action(dir, stale).await.is_err());
        assert_eq!(git(dir, &["rev-parse", "HEAD"]).await, head);
    }
    fs::write(dir.join("compose.yml"), "local").unwrap();
    assert!(action(dir, reset("keep")).await.is_err());
    assert_eq!(
        fs::read_to_string(dir.join("compose.yml")).unwrap(),
        "local"
    );
    for mode in ["soft", "mixed", "hard", "keep"] {
        git(dir, &["reset", "--hard", &head]).await;
        fs::write(dir.join("local.txt"), "preserved").unwrap();
        action(dir, reset(mode)).await.unwrap();
        assert_eq!(git(dir, &["rev-parse", "HEAD"]).await, first);
        assert_eq!(
            git(dir, &["show", ":compose.yml"]).await,
            if mode == "soft" { "second" } else { "initial" }
        );
        assert_eq!(
            fs::read_to_string(dir.join("compose.yml")).unwrap(),
            if matches!(mode, "soft" | "mixed") {
                "second"
            } else {
                "initial"
            }
        );
        assert_eq!(
            fs::read_to_string(dir.join("local.txt")).unwrap(),
            "preserved"
        );
    }
}
