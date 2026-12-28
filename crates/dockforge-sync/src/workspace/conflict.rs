use dockforge_core::{DockForgeError, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::Path};

use super::{
    ensure_initialized,
    ignore::{project_path, write_text},
    integration::{operation, Kind},
    run_git, working_tree,
};
use crate::git_sync::run_git_bytes;

const LIMIT: usize = 1024 * 1024;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictFile {
    path: String,
    version: String,
    sensitive: bool,
    reversed: bool,
    mine_deleted: bool,
    theirs_deleted: bool,
    mine: Option<String>,
    theirs: Option<String>,
    base: Option<String>,
    result: Option<String>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum Choice {
    Mine,
    Theirs,
    Edited,
}

#[derive(Deserialize)]
pub struct Resolution {
    path: String,
    version: String,
    choice: Choice,
    content: Option<String>,
    #[serde(default)]
    confirmed: bool,
}

fn invalid(message: &str) -> DockForgeError {
    DockForgeError::InvalidInput(message.into())
}

fn text(bytes: Vec<u8>) -> Option<String> {
    if bytes.contains(&0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

async fn blob(dir: &Path, hash: Option<&str>) -> Result<Option<String>> {
    let Some(hash) = hash else {
        return Ok(Some(String::new()));
    };
    let size = run_git(dir, &["cat-file", "-s", hash], None, None).await?;
    if size.trim().parse::<usize>().unwrap_or(usize::MAX) > LIMIT {
        return Ok(None);
    }
    Ok(text(
        run_git_bytes(dir, &["cat-file", "blob", hash], None, None).await?,
    ))
}

pub async fn conflict_file(dir: &Path, path: &str) -> Result<ConflictFile> {
    ensure_initialized(dir)?;
    let tree = working_tree(dir).await?;
    let change = tree
        .changes
        .iter()
        .find(|c| c.path == path && c.status == "U")
        .ok_or_else(|| invalid("该文件已不处于冲突状态，请刷新"))?;
    let target = project_path(dir, path)?;
    let op = operation(dir, &tree)
        .await?
        .ok_or_else(|| invalid("冲突已变化"))?;
    let entries = run_git(
        dir,
        &[
            "--literal-pathspecs",
            "ls-files",
            "--unmerged",
            "-z",
            "--",
            path,
        ],
        None,
        None,
    )
    .await?;
    let mut stages = [None; 4];
    for entry in entries.split_terminator('\0') {
        let (record, actual) = entry
            .split_once('\t')
            .ok_or_else(|| invalid("无法读取冲突索引"))?;
        let mut fields = record.split(' ');
        let (Some("100644" | "100755"), Some(id), Some(stage @ ("1" | "2" | "3"))) =
            (fields.next(), fields.next(), fields.next())
        else {
            return Err(invalid("符号链接或子模块冲突需要在外部 Git 中处理"));
        };
        if actual != path {
            return Err(invalid("冲突路径不匹配"));
        }
        stages[(stage.as_bytes()[0] - b'0') as usize] = Some(id);
    }
    if stages[2].is_none() && stages[3].is_none() {
        return Err(invalid("冲突记录已变化或两侧均删除了此文件"));
    }
    // rebase 把本地提交重放到基底，Git 的 stage 3 才是用户正在重放的版本。
    let reversed = op.kind == Kind::Rebase;
    if reversed {
        stages.swap(2, 3);
    }
    let mut digest = Sha256::new();
    digest.update(op.token);
    digest.update(path.as_bytes());
    let sensitive = change.sensitive;
    let mut result = None;
    if target.try_exists()? {
        if !target.is_file() {
            return Err(invalid("此路径不是普通文件"));
        }
        let mut file = fs::File::open(&target)?;
        digest.update([1]);
        if !sensitive && file.metadata()?.len() <= LIMIT as u64 {
            let mut data = Vec::new();
            file.read_to_end(&mut data)?;
            digest.update(&data);
            result = text(data);
        } else {
            let mut buf = [0u8; 8192];
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                digest.update(&buf[..n]);
            }
        }
    }
    let (base, mine, theirs) = if result.is_some() {
        tokio::try_join!(
            blob(dir, stages[1]),
            blob(dir, stages[2]),
            blob(dir, stages[3])
        )?
    } else {
        (None, None, None)
    };
    if base.is_none() || mine.is_none() || theirs.is_none() {
        result = None;
    }
    Ok(ConflictFile {
        path: path.into(),
        version: hex::encode(digest.finalize()),
        sensitive,
        reversed,
        mine_deleted: stages[2].is_none(),
        theirs_deleted: stages[3].is_none(),
        base,
        mine,
        theirs,
        result,
    })
}

fn has_markers(content: &str) -> bool {
    content.lines().any(|line| {
        let marker = line.split([' ', '\t']).next().unwrap_or_default();
        marker.len() >= 7 && "<>|".bytes().any(|ch| marker.bytes().all(|b| b == ch))
    })
}

impl Resolution {
    pub(super) async fn apply(self, dir: &Path) -> Result<()> {
        let path = self.path.as_str();
        let file = conflict_file(dir, path).await?;
        if self.version != file.version {
            return Err(invalid("索引或本地文件已变化，请重新打开冲突后再应用"));
        }
        let mine = self.choice == Choice::Mine;
        let deletion = self.choice != Choice::Edited
            && if mine {
                file.mine_deleted
            } else {
                file.theirs_deleted
            };
        if (file.sensitive || deletion) && !self.confirmed {
            return Err(invalid("敏感文件或删除操作需要单独确认"));
        }
        if deletion {
            run_git(dir, &["--literal-pathspecs", "rm", "--", path], None, None).await?;
            return Ok(());
        }
        if self.choice == Choice::Edited {
            let previous = file.result.ok_or_else(|| invalid("无法手动合并这个文件"))?;
            let content = self.content.ok_or_else(|| invalid("缺少合并结果"))?;
            if content.len() > LIMIT * 2 || content.contains('\0') || has_markers(&content) {
                return Err(invalid("请检查文件大小并移除剩余冲突标记"));
            }
            let mut content = content.replace("\r\n", "\n");
            if previous.contains("\r\n") {
                content = content.replace('\n', "\r\n");
            }
            write_text(&project_path(dir, path)?, &content)?;
        } else {
            let side = if mine != file.reversed {
                "--ours"
            } else {
                "--theirs"
            };
            run_git(
                dir,
                &["--literal-pathspecs", "checkout", side, "--", path],
                None,
                None,
            )
            .await?;
        }
        run_git(dir, &["--literal-pathspecs", "add", "--", path], None, None).await?;
        Ok(())
    }
}
