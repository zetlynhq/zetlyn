//! The working folder: the folder `zetlyn` was started in. Zetlyn keeps everything there:
//!
//! - `data/`: the data. The kernel's event log (`events.db`), vault (`vault.db`), snapshots
//!   (`snapshots.db`), the data store with all files (`files/`) and its log (`kernel.log`), and
//!   Zetlyn's search index (`search.db`, rebuilt by itself).
//! - `blocks/`: installed block apps, their builds, and blocks being built with Claude Code.
//! - `models/`: models downloaded on request (search by meaning).
//! - `.keys/`: the keys. `instance.key` is the one secret; all others come from it.
//!
//! Zetlyn starts only in an empty folder or in one that is already a working folder (it has
//! `.keys/instance.key`), so it never spreads files into a folder by mistake.

use std::path::PathBuf;

pub struct Workspace {
    pub root: PathBuf,
}

/// Files a folder may hold and still count as empty (the Finder's own).
const IGNORED: &[&str] = &[".DS_Store", ".localized"];

impl Workspace {
    /// The current folder, if it is empty or already a working folder; its folders created.
    pub fn here() -> Result<Workspace, String> {
        let root = std::env::current_dir().map_err(|e| e.to_string())?;
        let ws = Workspace { root };
        if !ws.keys_dir().join(crate::keys::INSTANCE).exists() {
            let others: Vec<String> = std::fs::read_dir(&ws.root)
                .map_err(|e| e.to_string())?
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| !IGNORED.contains(&n.as_str()) && !["data", "blocks", "models", ".keys"].contains(&n.as_str()))
                .collect();
            if !others.is_empty() {
                return Err(format!(
                    "{} is not a Zetlyn working folder and not empty ({}{}). Start Zetlyn in an empty folder (a new working folder) or in an existing one (it has .keys/instance.key).",
                    ws.root.display(),
                    others.iter().take(3).cloned().collect::<Vec<_>>().join(", "),
                    if others.len() > 3 { ", …" } else { "" }
                ));
            }
        }
        for d in [ws.data_dir(), ws.blocks_dir(), ws.keys_dir()] {
            std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        Ok(ws)
    }

    /// `data/`: the kernel's stores and log, the data store with all files, the search index.
    pub fn data_dir(&self) -> PathBuf {
        self.root.join("data")
    }

    /// `blocks/`: installed block apps and builds.
    pub fn blocks_dir(&self) -> PathBuf {
        self.root.join("blocks")
    }

    /// `.keys/`: the instance key (the seed) and the keys and grants made from it.
    pub fn keys_dir(&self) -> PathBuf {
        self.root.join(".keys")
    }

    /// `models/`: models Zetlyn downloaded on your request (the embedding model for search).
    pub fn models_dir(&self) -> PathBuf {
        self.root.join("models")
    }

    /// The working folder itself (Zetlyn's browser profile is `browser/` in it, M4 4.1).
    pub fn root_dir(&self) -> PathBuf {
        self.root.clone()
    }
}
