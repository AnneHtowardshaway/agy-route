//! MCP 写入模式 Worker 的「同仓库单写者」接力租约（BUG-P1-19）。
//!
//! 设计要点：
//! 1. **租约键 = 写入根目录**：优先取 `git rev-parse --show-toplevel` 的规范化路径，非 git 目录取 `canonicalize`；
//!    `cwd` 与每个 `--add-dir` 各算一个根，任意两根互为祖先/后代或相同即视为冲突。
//! 2. **进程内 + 跨进程统一互斥**：登记表 `mcp-write-leases.json` 的读改写全程持有 `mcp-write-leases.lock`
//!    的 OS 级排他文件锁（Unix `flock` / Windows `LockFileEx`），覆盖多个 MCP 客户端各自拉起的 `mcp_server` 进程；
//!    进程崩溃时 OS 自动释放文件锁，登记表采用临时文件 + rename 原子替换。
//! 3. **接力语义，冲突即拒绝**：已有运行中的写入任务占用重叠根目录时立即返回错误（带持有者 `job_id` 与别名，不含邮箱），
//!    不排队、不静默等待，由编排方 `agy_wait` 后再接力。
//! 4. **RAII 释放 + 失效回收**：租约随 `Drop` 释放；持有进程已退出或租约超过任务硬上限的条目在下次获取时自动回收，
//!    防止崩溃残留或 PID 复用导致永久误锁。

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::core::keyring_win::{atomic_write, is_pid_alive};
use crate::core::mcp_runner::MAX_WORKER_TIMEOUT_SECS;

const REGISTRY_FILE: &str = "mcp-write-leases.json";
const LOCK_FILE: &str = "mcp-write-leases.lock";
/// 租约最长存活：任务硬上限 + 后台收尾余量，超过即视为崩溃残留（防 PID 复用误锁）。
const LEASE_MAX_AGE_SECS: i64 = MAX_WORKER_TIMEOUT_SECS as i64 + 15 + 120;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct LeaseEntry {
    job_id: String,
    roots: Vec<String>,
    holder: String,
    pid: u32,
    acquired_at: i64,
}

/// 同仓库单写者租约 RAII 守卫：`Drop` 时自动从登记表注销。
#[derive(Debug)]
pub struct RepoWriteLease {
    data_dir: PathBuf,
    job_id: String,
    released: bool,
}

/// 解析写入租约根目录：git 仓库取顶层目录，否则取规范化后的目录本身。
pub fn resolve_write_root(dir: &Path) -> PathBuf {
    let canonical_dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(&canonical_dir)
        .args(["rev-parse", "--show-toplevel"])
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    if let Ok(out) = cmd.output()
        && out.status.success()
    {
        let top = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !top.is_empty() {
            let top_path = PathBuf::from(top);
            return top_path.canonicalize().unwrap_or(top_path);
        }
    }
    canonical_dir
}

fn roots_overlap(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

fn open_lock_file(data_dir: &Path) -> Result<File> {
    std::fs::create_dir_all(data_dir)
        .with_context(|| format!("创建数据目录失败: {}", data_dir.display()))?;
    let lock_path = data_dir.join(LOCK_FILE);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .with_context(|| format!("打开写入租约锁文件失败: {}", lock_path.display()))?;
    file.lock()
        .with_context(|| format!("获取写入租约排他锁失败: {}", lock_path.display()))?;
    Ok(file)
}

fn read_registry(data_dir: &Path) -> Result<Vec<LeaseEntry>> {
    let path = data_dir.join(REGISTRY_FILE);
    match std::fs::read(&path) {
        Ok(bytes) if bytes.iter().all(u8::is_ascii_whitespace) => Ok(Vec::new()),
        Ok(bytes) => serde_json::from_slice(&bytes).with_context(|| {
            format!(
                "写入租约登记表已损坏（Fail-Closed 拒绝写入派发），确认没有运行中的 MCP 写入任务后删除该文件重试: {}",
                path.display()
            )
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e).with_context(|| format!("读取写入租约登记表失败: {}", path.display())),
    }
}

fn write_registry(data_dir: &Path, entries: &[LeaseEntry]) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(entries)?;
    atomic_write(&data_dir.join(REGISTRY_FILE), &bytes)
}

fn is_entry_live(entry: &LeaseEntry, now: i64) -> bool {
    is_pid_alive(entry.pid) && now.saturating_sub(entry.acquired_at) <= LEASE_MAX_AGE_SECS
}

impl RepoWriteLease {
    /// 以 `job_id` 名义为一组写入根目录获取单写者租约；与任一存活租约根目录重叠即返回错误。
    pub fn acquire(
        data_dir: &Path,
        roots: Vec<PathBuf>,
        job_id: &str,
        holder: &str,
    ) -> Result<Self> {
        if roots.is_empty() {
            bail!("写入租约至少需要一个根目录");
        }
        let _lock = open_lock_file(data_dir)?;
        let now = chrono::Utc::now().timestamp();
        let mut entries = read_registry(data_dir)?;
        entries.retain(|e| is_entry_live(e, now));

        for entry in &entries {
            for held in &entry.roots {
                let held_path = Path::new(held);
                if let Some(req) = roots.iter().find(|r| roots_overlap(r, held_path)) {
                    bail!(
                        "同仓库单写者接力：目录 {} 与运行中的写入任务 {}（账号 {}）占用的 {} 重叠，已拒绝本次写入派发；请先 agy_wait 等待该任务结束后再接力，或改用只读 plan 模式",
                        req.display(),
                        entry.job_id,
                        entry.holder,
                        held
                    );
                }
            }
        }

        entries.push(LeaseEntry {
            job_id: job_id.to_string(),
            roots: roots.iter().map(|r| r.display().to_string()).collect(),
            holder: holder.to_string(),
            pid: std::process::id(),
            acquired_at: now,
        });
        write_registry(data_dir, &entries)?;

        Ok(Self {
            data_dir: data_dir.to_path_buf(),
            job_id: job_id.to_string(),
            released: false,
        })
    }

    /// 主动注销租约（幂等）；失败时保留条目，由持有进程退出或超龄后自动回收。
    pub fn release(&mut self) {
        if self.released {
            return;
        }
        self.released = true;
        let Ok(_lock) = open_lock_file(&self.data_dir) else {
            return;
        };
        let Ok(mut entries) = read_registry(&self.data_dir) else {
            return;
        };
        let pid = std::process::id();
        let before = entries.len();
        entries.retain(|e| !(e.job_id == self.job_id && e.pid == pid));
        if entries.len() != before {
            let _ = write_registry(&self.data_dir, &entries);
        }
    }
}

impl Drop for RepoWriteLease {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "agy-write-lease-{tag}-{}",
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    #[test]
    fn same_root_second_writer_is_rejected_until_released() {
        let data = temp_dir("data1");
        let repo = temp_dir("repo1");
        let first = RepoWriteLease::acquire(&data, vec![repo.clone()], "agy-first", "a").unwrap();
        let err = RepoWriteLease::acquire(&data, vec![repo.clone()], "agy-second", "b")
            .unwrap_err()
            .to_string();
        assert!(err.contains("agy-first"), "错误应包含持有者 job_id: {err}");
        assert!(err.contains("agy_wait"));
        drop(first);
        let again = RepoWriteLease::acquire(&data, vec![repo.clone()], "agy-third", "c");
        assert!(again.is_ok(), "释放后应可立即接力");
    }

    #[test]
    fn ancestor_or_descendant_roots_conflict_but_disjoint_roots_do_not() {
        let data = temp_dir("data2");
        let parent = temp_dir("repo2");
        let child = parent.join("sub");
        std::fs::create_dir_all(&child).unwrap();
        let sibling = temp_dir("repo2b");

        let _held = RepoWriteLease::acquire(&data, vec![child.clone()], "agy-child", "a").unwrap();
        assert!(RepoWriteLease::acquire(&data, vec![parent.clone()], "agy-parent", "b").is_err());
        assert!(
            RepoWriteLease::acquire(
                &data,
                vec![sibling.clone(), parent.clone()],
                "agy-mixed",
                "c"
            )
            .is_err(),
            "--add-dir 中任一根重叠也应拒绝"
        );
        assert!(RepoWriteLease::acquire(&data, vec![sibling], "agy-sibling", "d").is_ok());
    }

    #[test]
    fn dead_pid_and_overage_entries_are_reclaimed() {
        let data = temp_dir("data3");
        let repo = temp_dir("repo3");
        let now = chrono::Utc::now().timestamp();
        let stale = vec![
            LeaseEntry {
                job_id: "agy-dead".into(),
                roots: vec![repo.display().to_string()],
                holder: "x".into(),
                pid: u32::MAX,
                acquired_at: now,
            },
            LeaseEntry {
                job_id: "agy-old".into(),
                roots: vec![repo.display().to_string()],
                holder: "y".into(),
                pid: std::process::id(),
                acquired_at: now - LEASE_MAX_AGE_SECS - 10,
            },
        ];
        write_registry(&data, &stale).unwrap();
        let lease = RepoWriteLease::acquire(&data, vec![repo], "agy-fresh", "z").unwrap();
        let entries = read_registry(&data).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].job_id, "agy-fresh");
        drop(lease);
        assert!(read_registry(&data).unwrap().is_empty());
    }

    #[test]
    fn corrupted_registry_fails_closed() {
        let data = temp_dir("data4");
        let repo = temp_dir("repo4");
        std::fs::write(data.join(REGISTRY_FILE), b"{not json").unwrap();
        let err = RepoWriteLease::acquire(&data, vec![repo], "agy-x", "a")
            .unwrap_err()
            .to_string();
        assert!(err.contains("Fail-Closed"), "{err}");
    }

    #[test]
    fn concurrent_acquire_on_same_root_admits_exactly_one_writer() {
        let data = temp_dir("data5");
        let repo = temp_dir("repo5");
        let n = 8;
        let barrier = Arc::new(Barrier::new(n));
        let handles: Vec<_> = (0..n)
            .map(|i| {
                let (data, repo, barrier) = (data.clone(), repo.clone(), barrier.clone());
                std::thread::spawn(move || {
                    barrier.wait();
                    RepoWriteLease::acquire(&data, vec![repo], &format!("agy-t{i}"), "t")
                })
            })
            .collect();
        let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    }

    /// 跨进程辅助：仅在父测试通过环境变量拉起时生效，持有租约直到被父进程强杀。
    #[test]
    #[ignore = "仅供 cross_process_lease_blocks_other_process_and_reclaims_after_kill 拉起的子进程使用"]
    fn helper_hold_lease_in_child_process() {
        let (Ok(data), Ok(repo)) = (
            std::env::var("AGY_LEASE_TEST_DATA"),
            std::env::var("AGY_LEASE_TEST_REPO"),
        ) else {
            return;
        };
        let _lease = RepoWriteLease::acquire(
            Path::new(&data),
            vec![PathBuf::from(repo)],
            "agy-child-proc",
            "child",
        )
        .unwrap();
        println!("AGY_LEASE_HELD");
        use std::io::Write;
        let _ = std::io::stdout().flush();
        std::thread::sleep(std::time::Duration::from_secs(30));
    }

    #[test]
    fn cross_process_lease_blocks_other_process_and_reclaims_after_kill() {
        use std::io::{BufRead, BufReader};
        let data = temp_dir("xproc-data");
        let repo = temp_dir("xproc-repo");
        let exe = std::env::current_exe().unwrap();
        let mut child = Command::new(exe)
            .args([
                "--exact",
                "core::mcp_write_lease::tests::helper_hold_lease_in_child_process",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("AGY_LEASE_TEST_DATA", &data)
            .env("AGY_LEASE_TEST_REPO", &repo)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();

        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if line.contains("AGY_LEASE_HELD") {
                    let _ = tx.send(());
                    break;
                }
            }
        });
        if rx.recv_timeout(std::time::Duration::from_secs(20)).is_err() {
            let _ = child.kill();
            panic!("子进程未能在 20s 内持有租约");
        }

        let err = RepoWriteLease::acquire(&data, vec![repo.clone()], "agy-parent-proc", "parent")
            .unwrap_err()
            .to_string();
        assert!(err.contains("agy-child-proc"), "跨进程应被拒绝: {err}");

        // 模拟持有进程崩溃：强杀后租约应按 PID 失效自动回收
        child.kill().unwrap();
        let _ = child.wait();
        assert!(
            RepoWriteLease::acquire(&data, vec![repo], "agy-parent-proc", "parent").is_ok(),
            "持有进程退出后应自动回收租约"
        );
    }

    #[test]
    fn resolve_write_root_maps_git_subdir_to_toplevel() {
        let repo = temp_dir("git");
        let init_ok = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["init", "-q"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !init_ok {
            eprintln!("跳过：本机无可用 git");
            return;
        }
        let nested = repo.join("src").join("deep");
        std::fs::create_dir_all(&nested).unwrap();
        assert_eq!(resolve_write_root(&nested), repo);

        let plain = temp_dir("plain");
        assert_eq!(resolve_write_root(&plain), plain);
    }
}
