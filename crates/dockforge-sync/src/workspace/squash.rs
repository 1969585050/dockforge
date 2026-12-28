use std::{io::Write, path::Path};

use dockforge_core::{DockForgeError, Result};

use super::{run_git, validate_hash, working_tree};

fn invalid(message: &str) -> DockForgeError {
    DockForgeError::InvalidInput(message.into())
}

// 用原提交的树创建新对象，不检出文件，也不读取或改写暂存区。
async fn rewrite(
    dir: &Path,
    author: &str,
    snapshot: &str,
    parent: Option<&str>,
    message: Option<&str>,
) -> Result<String> {
    let metadata = run_git(
        dir,
        &[
            "show",
            "-s",
            "--no-show-signature",
            "--format=%an%x00%ae%x00%aI%x00%B",
            author,
            "--",
        ],
        None,
        None,
    )
    .await?;
    let mut fields = metadata.splitn(4, '\0');
    let mut field = || fields.next().ok_or_else(|| invalid("无法读取原提交"));
    let env = [
        ("GIT_AUTHOR_NAME", field()?),
        ("GIT_AUTHOR_EMAIL", field()?),
        ("GIT_AUTHOR_DATE", field()?),
    ];
    let original = field()?;
    let mut file = tempfile::NamedTempFile::new()?;
    file.write_all(
        message
            .unwrap_or_else(|| original.strip_suffix('\n').unwrap_or(original))
            .as_bytes(),
    )?;
    file.flush()?;
    let tree = format!("{snapshot}^{{tree}}");
    let path = file
        .path()
        .to_str()
        .ok_or_else(|| invalid("临时文件路径无效"))?;
    let mut args = vec!["commit-tree", &tree, "-F", path];
    if let Some(parent) = parent {
        args.extend(["-p", parent]);
    }
    let result = run_git(dir, &args, None, Some(&env)).await?;
    validate_hash(result.trim())?;
    Ok(result.trim().to_owned())
}

pub(super) async fn apply(
    dir: &Path,
    branch: &str,
    head: &str,
    commits: &[String],
    message: &str,
) -> Result<()> {
    if commits.len() < 2 || message.is_empty() || message.contains('\0') {
        return Err(invalid("请选中至少两条连续提交并填写提交信息"));
    }
    validate_hash(head)?;
    for hash in commits {
        validate_hash(hash)?;
    }
    let status = working_tree(dir).await?;
    if status.branch.as_deref() != Some(branch)
        || status.head.as_deref() != Some(head)
        || status.has_conflicts
    {
        return Err(invalid("分支、提交或冲突状态已变化，请刷新后重试"));
    }
    let oldest = &commits[commits.len() - 1];
    let history = run_git(
        dir,
        &["rev-list", "--parents", "--first-parent", head, "--"],
        None,
        None,
    )
    .await?;
    let mut chain = Vec::new();
    for line in history.lines() {
        let mut fields = line.split_whitespace();
        let hash = fields.next().ok_or_else(|| invalid("提交记录无效"))?;
        let parent = fields.next();
        if fields.next().is_some() {
            return Err(invalid("压缩范围及后续历史不能包含合并提交"));
        }
        chain.push((hash, parent));
        if hash == oldest {
            break;
        }
    }
    let newer = chain.len().saturating_sub(commits.len());
    if !chain[newer..]
        .iter()
        .map(|item| item.0)
        .eq(commits.iter().map(String::as_str))
    {
        return Err(invalid("请选择当前分支上连续的提交"));
    }
    let parent = chain.last().and_then(|item| item.1);
    if parent.is_none()
        && run_git(dir, &["rev-parse", "--is-shallow-repository"], None, None)
            .await?
            .trim()
            == "true"
    {
        return Err(invalid("请先获取完整仓库历史再压缩根提交"));
    }

    let mut next = rewrite(dir, oldest, &commits[0], parent, Some(message)).await?;
    for &(hash, _) in chain[..newer].iter().rev() {
        next = rewrite(dir, hash, hash, Some(&next), None).await?;
    }
    // 仅在分支仍指向预览时的 HEAD 时更新，失败后旧历史不变。
    let reference = format!("refs/heads/{branch}");
    run_git(
        dir,
        &[
            "update-ref",
            "-m",
            "DockForge: squash commits",
            &reference,
            &next,
            head,
        ],
        None,
        None,
    )
    .await?;
    Ok(())
}
