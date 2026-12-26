//! The kernable kernel as a child process, with its data in `data/` and its keys in `.keys/`,
//! trusting the root key Zetlyn derives from the instance key (not `--dev`).
//! Zetlyn uses kernable unchanged: the `kernable` binary from `ZETLYN_KERNEL`, else the one next
//! to Zetlyn's own executable (as the app ships it; `get-kernable.sh` puts it there), else the PATH.

use std::{net::TcpListener, path::PathBuf, process::Stdio, time::Duration};

use tokio::process::{Child, Command};

use crate::workspace::Workspace;

pub struct Kernel {
    pub url: String,
    /// kernable's own dashboard (read-only, this computer only): processes, events, data.
    pub ui: String,
    /// `data/`: the kernel's stores and log.
    pub dir: PathBuf,
    /// `.keys/`.
    pub keys: PathBuf,
    /// The instance key: every other key comes from it (see `keys`).
    pub seed: [u8; 32],
    child: Child,
}

/// `ZETLYN_KERNEL`, else `kernable` next to this executable, else `kernable` from the PATH.
pub fn binary() -> String {
    if let Ok(path) = std::env::var("ZETLYN_KERNEL") {
        return path;
    }
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(format!("kernable{}", std::env::consts::EXE_SUFFIX))))
        .filter(|beside| beside.is_file())
        .map(|beside| beside.display().to_string())
        .unwrap_or_else(|| "kernable".to_string())
}

/// The kernels started for this instance key whose Zetlyn is gone (their parent is launchd, pid 1),
/// from `ps -A -o pid=,ppid=,command=`. A kernel whose Zetlyn still runs is not among them.
#[cfg_attr(windows, allow(dead_code))]
fn left_behind(ps: &str, instance_key: &str) -> Vec<u32> {
    let mark = format!("--instance-key {instance_key} ");
    ps.lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            let (pid, ppid) = (w.next()?.parse::<u32>().ok()?, w.next()?.parse::<u32>().ok()?);
            let program = w.next()?;
            let is_kernel = program.rsplit('/').next() == Some("kernable") && w.next() == Some("start");
            let rest = format!("{} ", w.collect::<Vec<_>>().join(" "));
            (ppid == 1 && is_kernel && rest.contains(&mark)).then_some(pid)
        })
        .collect()
}

/// Ends kernels left behind for this instance key: SIGTERM (requests finish, the store closes),
/// SIGKILL only if one is still there after 15 s.
#[cfg(windows)]
async fn end_left_behind(instance_key: &str) {
    // Windows: a kernel whose Zetlyn is gone has a parent that no longer runs. It is in another
    // console, so Ctrl+Break cannot reach it: it is ended (its store was written as it went).
    let mark = format!("--instance-key {instance_key} ");
    let kernels = tokio::task::spawn_blocking(crate::win::kernels).await.unwrap_or_default();
    for (pid, ppid, line) in kernels {
        if format!("{line} ").contains(&mark) && !crate::win::alive(ppid) {
            eprintln!("zetlyn: ending a kernel an earlier Zetlyn left behind (pid {pid})");
            crate::win::kill_tree(pid);
        }
    }
}

#[cfg(unix)]
async fn end_left_behind(instance_key: &str) {
    let Ok(out) = Command::new("ps").args(["-A", "-o", "pid=,ppid=,command="]).output().await else { return };
    for pid in left_behind(&String::from_utf8_lossy(&out.stdout), instance_key) {
        eprintln!("zetlyn: ending a kernel an earlier Zetlyn left behind (pid {pid})");
        let _ = Command::new("kill").args(["-TERM", &pid.to_string()]).status().await;
        for _ in 0..150 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if !Command::new("kill").args(["-0", &pid.to_string()]).status().await.map(|s| s.success()).unwrap_or(false) {
                break;
            }
        }
        let _ = Command::new("kill").args(["-KILL", &pid.to_string()]).status().await;
    }
}

impl Kernel {
    pub async fn start(ws: &Workspace) -> Result<Kernel, kernable::BoxError> {
        let binary = binary();
        let dir = ws.data_dir();
        let keys = ws.keys_dir();
        let port = free_port()?;
        let url = format!("http://127.0.0.1:{port}");
        // The kernel's dashboard on a fixed port if it is free (ZETLYN_KERNEL_UI, default 7241).
        let wanted: u16 = std::env::var("ZETLYN_KERNEL_UI").ok().and_then(|p| p.parse().ok()).unwrap_or(7241);
        let ui_port = if TcpListener::bind(("127.0.0.1", wanted)).is_ok() { wanted } else { free_port()? };
        let ui = format!("http://127.0.0.1:{ui_port}");
        let log = std::fs::File::create(dir.join("kernel.log"))?;
        // The instance key is the one seed; root.pub and Zetlyn's key and grant come from it.
        let seed = crate::keys::prepare(&keys)?;
        let key = |name: &str| keys.join(name).display().to_string();
        // A kernel left behind by an earlier Zetlyn that crashed holds the store, and a new one
        // could not start (found by a crash test, 2026-12-20). End it first.
        end_left_behind(&key(crate::keys::INSTANCE)).await;
        let mut command = Command::new(&binary);
        command.arg("start");
        // Windows: its own process group, so Ctrl+Break reaches it alone; a short drain, as Windows
        // gives programs about 5 s when you log off.
        #[cfg(windows)]
        command.creation_flags(crate::win::CREATE_NEW_PROCESS_GROUP).args(["--drain-timeout-ms", "3000"]);
        let child = command
            .args(["--root", &key("root.pub"), "--instance-key", &key(crate::keys::INSTANCE), "--durability", "normal"])
            // Names that say what is inside, all in data/.
            .args(["--store", "sqlite:events.db", "--snapshots", "sqlite:snapshots.db", "--vault-store", "sqlite:vault.db"])
            .args(["--listen", &format!("127.0.0.1:{port}"), "--ui-listen", &format!("127.0.0.1:{ui_port}")])
            // All files (documents, attachments) go to the data store in `data/files/`.
            .args(["--data-store", "file:files"])
            .current_dir(&dir)
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log)
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("cannot start the kernel `{binary}` ({e}); put kernable next to Zetlyn (./get-kernable.sh), install it (see kernable.com) or set ZETLYN_KERNEL to the kernable binary"))?;
        let mut kernel = Kernel { url, ui, dir, keys, seed, child };
        kernel.wait_ready(port).await?;
        Ok(kernel)
    }

    /// Stops the kernel the way it expects (SIGTERM: running requests finish, stores close),
    /// and kills it only if it has not stopped after 15 s.
    pub async fn stop(mut self) {
        if let Some(pid) = self.child.id() {
            #[cfg(unix)]
            let _ = Command::new("kill").args(["-TERM", &pid.to_string()]).status().await;
            #[cfg(windows)]
            crate::win::ctrl_break(pid);
            if let Ok(status) = tokio::time::timeout(Duration::from_secs(15), self.child.wait()).await {
                println!("kernel stopped ({})", status.map(|s| s.to_string()).unwrap_or_else(|e| e.to_string()));
                return;
            }
        }
        eprintln!("zetlyn: the kernel did not stop within 15 s: ended it");
        let _ = self.child.kill().await;
    }

    pub fn app_key(&self) -> PathBuf {
        self.keys.join("app.key")
    }

    async fn wait_ready(&mut self, port: u16) -> Result<(), kernable::BoxError> {
        for _ in 0..100 {
            if let Some(status) = self.child.try_wait()? {
                return Err(format!("the kernel stopped ({status}); see {}", self.dir.join("kernel.log").display()).into());
            }
            if tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok() && self.app_key().exists() {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        Err(format!("the kernel did not start within 10 s; see {}", self.dir.join("kernel.log").display()).into())
    }
}

fn free_port() -> std::io::Result<u16> {
    Ok(TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_kernels_of_this_folder_without_their_zetlyn_are_left_behind() {
        let ps = "  101     1 /x/kernable start --root /a/.keys/root.pub --instance-key /a/.keys/instance.key --durability normal
  102   900 /x/kernable start --root /a/.keys/root.pub --instance-key /a/.keys/instance.key --durability normal
  103     1 /x/kernable start --root /b/.keys/root.pub --instance-key /b/.keys/instance.key --durability normal
  104     1 /x/kernable start --root /a/.keys/root.pub --instance-key /a/.keys/instance.key2 --durability normal
  105     1 /bin/zsh -c echo --instance-key /a/.keys/instance.key start";
        assert_eq!(super::left_behind(ps, "/a/.keys/instance.key"), vec![101]);
    }
}
