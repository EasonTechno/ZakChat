//! Persistent per-contact workspace ("hands" file layer).
//!
//! Each virtual contact owns one isolated directory under
//! `WORKSPACE_ROOT/{contact_id}`. The same directory is bind-mounted into the
//! contact's sandbox container at `/workspace`, so files survive container
//! stop/restart/rebuild, and every workspace tool call is executed by the host
//! worker process (strict path validation, symlink-escape rejection, size/quota
//! limits, soft-delete trash and audit) instead of trusting the sandbox.
//!
//! Path rules (`normalize_rel_path`):
//! - relative to the contact workspace root only; `/abs`, `..`, `\`, NUL and
//!   `.trash` components are rejected (`path_escape` / `invalid_path`);
//! - every existing component is checked with `symlink_metadata`: symlinks are
//!   never followed (`path_escape`), and the final path is additionally
//!   canonicalized and verified to stay inside the contact root.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::config::Config;
use crate::error::{AppError, AppResult};
use crate::repos::NewAuditLog;
use crate::state::AppState;

pub const WORKSPACE_TOOL_NAMES: &[&str] = &[
    "workspace_list",
    "workspace_read",
    "workspace_write",
    "workspace_edit",
    "workspace_mkdir",
    "workspace_move",
    "workspace_delete",
    "workspace_search",
    "workspace_stat",
];

/// Host-side media tools that piggyback on the workspace tool endpoint
/// (executed asynchronously by `services::reply_media`, not by the file store).
pub const WORKSPACE_MEDIA_TOOL_NAMES: &[&str] = &["workspace_send_file"];

pub fn is_executable_tool(name: &str) -> bool {
    WORKSPACE_TOOL_NAMES.contains(&name) || WORKSPACE_MEDIA_TOOL_NAMES.contains(&name)
}

pub const DEFAULT_QUOTA_BYTES: u64 = 256 * 1024 * 1024;
pub const DEFAULT_MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
pub const DEFAULT_MAX_READ_BYTES: usize = 256 * 1024;
pub const DEFAULT_MAX_LIST_ENTRIES: usize = 1000;
pub const DEFAULT_MAX_SEARCH_RESULTS: usize = 50;
pub const DEFAULT_MAX_SEARCH_FILE_BYTES: u64 = 1024 * 1024;
pub const DEFAULT_MAX_SEARCH_SCAN_BYTES: u64 = 16 * 1024 * 1024;
pub const TRASH_DIR: &str = ".trash";

const MAX_PATH_BYTES: usize = 1024;
const MAX_COMPONENT_BYTES: usize = 255;
const MAX_DEPTH: usize = 32;
const MAX_SNIPPET_CHARS: usize = 240;

#[derive(Debug, Clone)]
pub struct WorkspaceSettings {
    pub root: PathBuf,
    pub quota_bytes: u64,
    pub max_file_bytes: u64,
    pub max_read_bytes: usize,
    pub max_list_entries: usize,
    pub max_search_results: usize,
    pub max_search_file_bytes: u64,
    pub max_search_scan_bytes: u64,
    pub trash_enabled: bool,
}

impl WorkspaceSettings {
    pub fn from_config(config: &Config) -> Self {
        Self {
            root: PathBuf::from(&config.workspace_root),
            quota_bytes: config.workspace_quota_bytes,
            max_file_bytes: config.workspace_max_file_bytes,
            max_read_bytes: config.workspace_max_read_bytes,
            max_list_entries: DEFAULT_MAX_LIST_ENTRIES,
            max_search_results: DEFAULT_MAX_SEARCH_RESULTS,
            max_search_file_bytes: DEFAULT_MAX_SEARCH_FILE_BYTES,
            max_search_scan_bytes: DEFAULT_MAX_SEARCH_SCAN_BYTES,
            trash_enabled: config.workspace_trash_enabled,
        }
    }

    pub fn for_root(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            quota_bytes: DEFAULT_QUOTA_BYTES,
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            max_read_bytes: DEFAULT_MAX_READ_BYTES,
            max_list_entries: DEFAULT_MAX_LIST_ENTRIES,
            max_search_results: DEFAULT_MAX_SEARCH_RESULTS,
            max_search_file_bytes: DEFAULT_MAX_SEARCH_FILE_BYTES,
            max_search_scan_bytes: DEFAULT_MAX_SEARCH_SCAN_BYTES,
            trash_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceError {
    pub code: String,
    pub message: String,
}

impl WorkspaceError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
        }
    }

    fn io(context: &str, err: std::io::Error) -> Self {
        Self::new("io_error", format!("{context}: {err}"))
    }

    pub fn to_tool_response(&self) -> Value {
        json!({"ok": false, "error": {"code": self.code, "message": self.message}})
    }
}

impl std::fmt::Display for WorkspaceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for WorkspaceError {}

pub type WorkspaceResult<T> = Result<T, WorkspaceError>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceFile {
    pub path: String,
    pub size: u64,
    pub modified_at: Option<DateTime<Utc>>,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceUsage {
    pub used_bytes: u64,
    pub quota_bytes: u64,
    pub trash_bytes: u64,
    pub file_count: u64,
}

/// Host-side workspace service: owns the per-contact directory and executes
/// all `workspace_*` tools. Mutations are serialized per contact in-process.
#[derive(Clone)]
pub struct WorkspaceStore {
    settings: WorkspaceSettings,
    locks: Arc<Mutex<HashMap<Uuid, Arc<Mutex<()>>>>>,
}

impl WorkspaceStore {
    pub fn new(settings: WorkspaceSettings) -> Self {
        Self {
            settings,
            locks: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn from_config(config: &Config) -> Self {
        Self::new(WorkspaceSettings::from_config(config))
    }

    pub fn settings(&self) -> &WorkspaceSettings {
        &self.settings
    }

    pub fn contact_dir(&self, contact_id: Uuid) -> PathBuf {
        self.settings.root.join(contact_id.to_string())
    }

    /// Best-effort root creation at process start (production deploy provisions
    /// the directory with the worker UID; this covers dev/test roots).
    pub fn ensure_root(&self) -> WorkspaceResult<()> {
        fs::create_dir_all(&self.settings.root)
            .map_err(|e| WorkspaceError::io("create workspace root", e))?;
        Ok(())
    }

    fn lock_for(&self, contact_id: Uuid) -> Arc<Mutex<()>> {
        let mut locks = self.locks.lock().unwrap_or_else(|e| e.into_inner());
        locks
            .entry(contact_id)
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    fn ensure_contact_dir(&self, contact_id: Uuid) -> WorkspaceResult<PathBuf> {
        let root = self.settings.root.as_path();
        fs::create_dir_all(root).map_err(|e| WorkspaceError::io("create workspace root", e))?;
        let dir = self.contact_dir(contact_id);
        if !dir.exists() {
            fs::create_dir_all(&dir)
                .map_err(|e| WorkspaceError::io("create contact workspace", e))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
            }
        }
        let meta = fs::symlink_metadata(&dir)
            .map_err(|e| WorkspaceError::io("stat contact workspace", e))?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(WorkspaceError::new(
                "path_escape",
                "contact workspace is not a real directory",
            ));
        }
        Ok(dir)
    }

    /// Deletes the whole per-contact workspace directory (virtual contact
    /// deletion). Also clears stale entries from the lock map.
    pub fn delete_contact_workspace(&self, contact_id: Uuid) -> WorkspaceResult<()> {
        let lock = self.lock_for(contact_id);
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let dir = self.contact_dir(contact_id);
        match fs::symlink_metadata(&dir) {
            Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {
                fs::remove_dir_all(&dir)
                    .map_err(|e| WorkspaceError::io("remove contact workspace", e))?;
            }
            Ok(_) => {
                fs::remove_file(&dir)
                    .map_err(|e| WorkspaceError::io("remove contact workspace", e))?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(WorkspaceError::io("stat contact workspace", e)),
        }
        self.locks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&contact_id);
        Ok(())
    }

    fn resolve(
        &self,
        contact_id: Uuid,
        raw: &str,
        allow_root: bool,
    ) -> WorkspaceResult<(PathBuf, String, PathBuf)> {
        let rel = normalize_rel_path(raw)?;
        if rel.is_empty() && !allow_root {
            return Err(WorkspaceError::new(
                "invalid_path",
                "a file path inside the workspace is required",
            ));
        }
        let root = self.ensure_contact_dir(contact_id)?;
        let root_canon = fs::canonicalize(&root)
            .map_err(|e| WorkspaceError::io("canonicalize workspace root", e))?;
        let full = if rel.is_empty() {
            root_canon.clone()
        } else {
            root_canon.join(&rel)
        };
        check_no_symlinks(&root_canon, &rel)?;
        if let Ok(meta) = fs::symlink_metadata(&full) {
            if meta.file_type().is_symlink() {
                return Err(WorkspaceError::new(
                    "path_escape",
                    "symbolic links are not allowed inside the workspace",
                ));
            }
            let canon = fs::canonicalize(&full)
                .map_err(|e| WorkspaceError::io("canonicalize workspace path", e))?;
            if !canon.starts_with(&root_canon) {
                return Err(WorkspaceError::new(
                    "path_escape",
                    "path resolves outside the workspace",
                ));
            }
        }
        Ok((root_canon, rel, full))
    }

    fn ensure_parent_dirs(&self, root: &Path, rel: &str) -> WorkspaceResult<()> {
        let Some((parent, _)) = rel.rsplit_once('/') else {
            return Ok(());
        };
        let mut cur = root.to_path_buf();
        for comp in parent.split('/') {
            cur.push(comp);
            match fs::symlink_metadata(&cur) {
                Ok(meta) => {
                    if meta.file_type().is_symlink() {
                        return Err(WorkspaceError::new(
                            "path_escape",
                            "symbolic links are not allowed inside the workspace",
                        ));
                    }
                    if !meta.is_dir() {
                        return Err(WorkspaceError::new(
                            "not_a_directory",
                            format!("`{comp}` is not a directory"),
                        ));
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    if let Err(create_err) = fs::create_dir(&cur) {
                        if create_err.kind() != std::io::ErrorKind::AlreadyExists {
                            return Err(WorkspaceError::io(
                                "create workspace directory",
                                create_err,
                            ));
                        }
                    }
                }
                Err(e) => return Err(WorkspaceError::io("stat workspace directory", e)),
            }
        }
        Ok(())
    }

    /// Executes one `workspace_*` tool and returns the JSON tool response
    /// (`{ok:true,output}` or `{ok:false,error}`). Never panics on bad input.
    pub fn execute_tool(&self, contact_id: Uuid, tool: &str, args: &Value) -> Value {
        match self.run_tool(contact_id, tool, args) {
            Ok(output) => json!({"ok": true, "output": output}),
            Err(err) => err.to_tool_response(),
        }
    }

    pub fn run_tool(&self, contact_id: Uuid, tool: &str, args: &Value) -> WorkspaceResult<Value> {
        let lock = self.lock_for(contact_id);
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let obj = args.as_object().ok_or_else(|| {
            WorkspaceError::new("invalid_args", "tool arguments must be a JSON object")
        })?;
        match tool {
            "workspace_list" => {
                let path = str_arg(obj, "path")?.unwrap_or("");
                let recursive = bool_arg(obj, "recursive")?.unwrap_or(false);
                self.op_list(contact_id, path, recursive)
            }
            "workspace_read" => {
                let path = required_str(obj, "path")?;
                let (offset, length) = read_range_args(obj)?;
                self.op_read(contact_id, path, offset, length)
            }
            "workspace_write" => {
                let path = required_str(obj, "path")?;
                let content = required_str(obj, "content")?;
                let append = bool_arg(obj, "append")?.unwrap_or(false);
                self.op_write(contact_id, path, content, append)
            }
            "workspace_edit" => {
                let path = required_str(obj, "path")?;
                let old = match str_arg(obj, "old")? {
                    Some(v) => v,
                    None => str_arg(obj, "search")?
                        .ok_or_else(|| WorkspaceError::new("invalid_args", "missing `old`"))?,
                };
                let new = match str_arg(obj, "new")? {
                    Some(v) => v,
                    None => str_arg(obj, "replace")?
                        .ok_or_else(|| WorkspaceError::new("invalid_args", "missing `new`"))?,
                };
                let replace_all = bool_arg(obj, "replace_all")?.unwrap_or(false);
                self.op_edit(contact_id, path, old, new, replace_all)
            }
            "workspace_mkdir" => {
                let path = required_str(obj, "path")?;
                self.op_mkdir(contact_id, path)
            }
            "workspace_move" => {
                let from = match str_arg(obj, "from")? {
                    Some(v) => v,
                    None => str_arg(obj, "source")?
                        .ok_or_else(|| WorkspaceError::new("invalid_args", "missing `from`"))?,
                };
                let to = match str_arg(obj, "to")? {
                    Some(v) => v,
                    None => str_arg(obj, "destination")?
                        .ok_or_else(|| WorkspaceError::new("invalid_args", "missing `to`"))?,
                };
                let overwrite = bool_arg(obj, "overwrite")?.unwrap_or(false);
                self.op_move(contact_id, from, to, overwrite)
            }
            "workspace_delete" => {
                let path = required_str(obj, "path")?;
                let permanent = bool_arg(obj, "permanent")?.unwrap_or(false);
                self.op_delete(contact_id, path, permanent)
            }
            "workspace_search" => {
                let query = required_str(obj, "query")?;
                let glob = str_arg(obj, "glob")?;
                self.op_search(contact_id, query, glob)
            }
            "workspace_stat" => {
                let path = str_arg(obj, "path")?.unwrap_or("");
                self.op_stat(contact_id, path)
            }
            other => Err(WorkspaceError::new(
                "unknown_tool",
                format!("unknown workspace tool `{other}`"),
            )),
        }
    }

    fn op_list(&self, contact_id: Uuid, raw_path: &str, recursive: bool) -> WorkspaceResult<Value> {
        let (_root, rel, full) = self.resolve(contact_id, raw_path, true)?;
        let meta = fs::symlink_metadata(&full).map_err(|_| {
            WorkspaceError::new("not_found", format!("path `{raw_path}` not found"))
        })?;
        if meta.file_type().is_symlink() {
            return Err(WorkspaceError::new(
                "path_escape",
                "symbolic links are not allowed inside the workspace",
            ));
        }
        if !meta.is_dir() {
            return Err(WorkspaceError::new(
                "not_a_directory",
                "path is not a directory",
            ));
        }
        let mut entries = Vec::new();
        let mut truncated = false;
        collect_entries(
            &full,
            &rel,
            recursive,
            0,
            self.settings.max_list_entries,
            &mut entries,
            &mut truncated,
        )?;
        Ok(json!({
            "path": rel,
            "entries": entries,
            "truncated": truncated,
        }))
    }

    pub fn usage(&self, contact_id: Uuid) -> WorkspaceResult<WorkspaceUsage> {
        let lock = self.lock_for(contact_id);
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        self.usage_locked(contact_id)
    }

    fn usage_locked(&self, contact_id: Uuid) -> WorkspaceResult<WorkspaceUsage> {
        let dir = self.contact_dir(contact_id);
        let mut total: u64 = 0;
        let mut trash: u64 = 0;
        let mut files: u64 = 0;
        let trash_dir = dir.join(TRASH_DIR);
        if dir.exists() {
            walk_usage(&dir, &trash_dir, &mut total, &mut trash, &mut files)?;
        }
        Ok(WorkspaceUsage {
            used_bytes: total,
            quota_bytes: self.settings.quota_bytes,
            trash_bytes: trash,
            file_count: files,
        })
    }

    fn op_read(
        &self,
        contact_id: Uuid,
        raw_path: &str,
        offset: u64,
        length: Option<u64>,
    ) -> WorkspaceResult<Value> {
        let (root, rel, _full) = self.resolve(contact_id, raw_path, false)?;
        let (mut file, meta) = open_beneath_entry(&root, &rel, false)?;
        let size = meta.len();
        let max = self.settings.max_read_bytes as u64;
        let want = length.unwrap_or(max).min(max);
        let start = offset.min(size);
        let to_read = want.min(size - start);
        file.seek(SeekFrom::Start(start))
            .map_err(|e| WorkspaceError::io("seek file", e))?;
        let mut buf = vec![0u8; to_read as usize];
        let mut filled = 0usize;
        while filled < buf.len() {
            let n = file
                .read(&mut buf[filled..])
                .map_err(|e| WorkspaceError::io("read file", e))?;
            if n == 0 {
                break;
            }
            filled += n;
        }
        buf.truncate(filled);
        if buf.contains(&0) {
            return Err(WorkspaceError::new(
                "binary_file",
                "file appears to be binary; workspace_read returns text only",
            ));
        }
        let text = match String::from_utf8(buf) {
            Ok(text) => text,
            Err(err) => {
                if err.utf8_error().error_len().is_some() {
                    return Err(WorkspaceError::new(
                        "binary_file",
                        "file is not valid UTF-8 text; workspace_read returns text only",
                    ));
                }
                // The read window cut a multi-byte UTF-8 sequence at the end.
                let valid = err.utf8_error().valid_up_to();
                let mut bytes = err.into_bytes();
                bytes.truncate(valid);
                String::from_utf8(bytes).unwrap_or_default()
            }
        };
        let end = start + text.len() as u64;
        Ok(json!({
            "path": rel,
            "size": size,
            "offset": start,
            "content": text,
            "truncated": end < size,
        }))
    }

    fn op_write(
        &self,
        contact_id: Uuid,
        raw_path: &str,
        content: &str,
        append: bool,
    ) -> WorkspaceResult<Value> {
        let (root, rel, full) = self.resolve(contact_id, raw_path, false)?;
        self.ensure_parent_dirs(&root, &rel)?;
        let existing = match fs::symlink_metadata(&full) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(WorkspaceError::new(
                        "path_escape",
                        "symbolic links are not allowed inside the workspace",
                    ));
                }
                if meta.is_dir() {
                    return Err(WorkspaceError::new("is_directory", "path is a directory"));
                }
                if !meta.is_file() {
                    return Err(WorkspaceError::new(
                        "not_a_file",
                        "path is not a regular file",
                    ));
                }
                Some(meta.len())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(WorkspaceError::io("stat file", e)),
        };
        let old_size = existing.unwrap_or(0);
        let incoming = content.len() as u64;
        let new_size = if append {
            old_size.saturating_add(incoming)
        } else {
            incoming
        };
        if new_size > self.settings.max_file_bytes {
            return Err(WorkspaceError::new(
                "too_large",
                format!(
                    "file would be {new_size} bytes (limit {} bytes)",
                    self.settings.max_file_bytes
                ),
            ));
        }
        let usage = self.usage_locked(contact_id)?;
        let delta = new_size as i128 - old_size as i128;
        if (usage.used_bytes as i128 + delta) > self.settings.quota_bytes as i128 {
            return Err(WorkspaceError::new(
                "quota_exceeded",
                format!(
                    "workspace quota exceeded ({} / {} bytes)",
                    usage.used_bytes as i128 + delta,
                    self.settings.quota_bytes
                ),
            ));
        }
        if append {
            let mut file = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&full)
                .map_err(|e| WorkspaceError::io("open file for append", e))?;
            file.write_all(content.as_bytes())
                .map_err(|e| WorkspaceError::io("append file", e))?;
        } else {
            write_atomic(&full, content.as_bytes())?;
        }
        Ok(json!({
            "path": rel,
            "bytes": new_size,
            "created": existing.is_none(),
            "appended": append,
        }))
    }

    fn op_edit(
        &self,
        contact_id: Uuid,
        raw_path: &str,
        old: &str,
        new: &str,
        replace_all: bool,
    ) -> WorkspaceResult<Value> {
        if old.is_empty() {
            return Err(WorkspaceError::new(
                "invalid_args",
                "`old` must not be empty",
            ));
        }
        let (root, rel, full) = self.resolve(contact_id, raw_path, false)?;
        let (mut file, meta) = open_beneath_entry(&root, &rel, false)?;
        if meta.len() > self.settings.max_file_bytes {
            return Err(WorkspaceError::new(
                "too_large",
                "file exceeds the edit size limit",
            ));
        }
        let mut raw = Vec::new();
        file.read_to_end(&mut raw)
            .map_err(|e| WorkspaceError::io("read file", e))?;
        let content = String::from_utf8(raw).map_err(|_| {
            WorkspaceError::new(
                "binary_file",
                "workspace_edit supports UTF-8 text files only",
            )
        })?;
        let occurrences = content.matches(old).count();
        if occurrences == 0 {
            return Err(WorkspaceError::new(
                "edit_target_not_found",
                "`old` was not found in the file",
            ));
        }
        if occurrences > 1 && !replace_all {
            return Err(WorkspaceError::new(
                "edit_ambiguous",
                format!(
                    "`old` occurs {occurrences} times; pass replace_all=true or a more specific snippet"
                ),
            ));
        }
        let updated = if replace_all {
            content.replace(old, new)
        } else {
            content.replacen(old, new, 1)
        };
        let new_size = updated.len() as u64;
        if new_size > self.settings.max_file_bytes {
            return Err(WorkspaceError::new(
                "too_large",
                format!(
                    "edited file would be {new_size} bytes (limit {} bytes)",
                    self.settings.max_file_bytes
                ),
            ));
        }
        let usage = self.usage_locked(contact_id)?;
        let delta = new_size as i128 - content.len() as i128;
        if (usage.used_bytes as i128 + delta) > self.settings.quota_bytes as i128 {
            return Err(WorkspaceError::new(
                "quota_exceeded",
                "workspace quota exceeded",
            ));
        }
        write_atomic(&full, updated.as_bytes())?;
        Ok(json!({
            "path": rel,
            "replaced": if replace_all { occurrences } else { 1 },
            "bytes": new_size,
        }))
    }

    fn op_mkdir(&self, contact_id: Uuid, raw_path: &str) -> WorkspaceResult<Value> {
        let (root, rel, full) = self.resolve(contact_id, raw_path, false)?;
        self.ensure_parent_dirs(&root, &rel)?;
        match fs::symlink_metadata(&full) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(WorkspaceError::new(
                        "path_escape",
                        "symbolic links are not allowed inside the workspace",
                    ));
                }
                if !meta.is_dir() {
                    return Err(WorkspaceError::new(
                        "already_exists",
                        "a file already exists at that path",
                    ));
                }
                Ok(json!({"path": rel, "created": false}))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&full).map_err(|e| WorkspaceError::io("create directory", e))?;
                Ok(json!({"path": rel, "created": true}))
            }
            Err(e) => Err(WorkspaceError::io("stat directory", e)),
        }
    }

    fn op_move(
        &self,
        contact_id: Uuid,
        raw_from: &str,
        raw_to: &str,
        overwrite: bool,
    ) -> WorkspaceResult<Value> {
        let (root, from_rel, from_full) = self.resolve(contact_id, raw_from, false)?;
        let (_root2, to_rel, to_full) = self.resolve(contact_id, raw_to, false)?;
        if from_rel == to_rel {
            return Err(WorkspaceError::new(
                "invalid_args",
                "source and destination are identical",
            ));
        }
        if from_rel.starts_with(&format!("{to_rel}/"))
            || to_rel.starts_with(&format!("{from_rel}/"))
        {
            return Err(WorkspaceError::new(
                "invalid_path",
                "cannot move a directory into itself or over its parent",
            ));
        }
        let from_meta = fs::symlink_metadata(&from_full).map_err(|_| {
            WorkspaceError::new("not_found", format!("path `{raw_from}` not found"))
        })?;
        if from_meta.file_type().is_symlink() {
            return Err(WorkspaceError::new(
                "path_escape",
                "symbolic links are not allowed inside the workspace",
            ));
        }
        self.ensure_parent_dirs(&root, &to_rel)?;
        match fs::symlink_metadata(&to_full) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(WorkspaceError::new(
                        "path_escape",
                        "symbolic links are not allowed inside the workspace",
                    ));
                }
                if !overwrite {
                    return Err(WorkspaceError::new(
                        "already_exists",
                        format!("destination `{raw_to}` already exists"),
                    ));
                }
                if meta.is_dir() {
                    return Err(WorkspaceError::new(
                        "is_directory",
                        "cannot overwrite a directory",
                    ));
                }
                fs::remove_file(&to_full)
                    .map_err(|e| WorkspaceError::io("remove overwritten file", e))?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(WorkspaceError::io("stat destination", e)),
        }
        fs::rename(&from_full, &to_full).map_err(|e| WorkspaceError::io("move path", e))?;
        Ok(json!({"from": from_rel, "to": to_rel, "moved": true}))
    }

    fn op_delete(
        &self,
        contact_id: Uuid,
        raw_path: &str,
        permanent: bool,
    ) -> WorkspaceResult<Value> {
        let (root, rel, full) = self.resolve(contact_id, raw_path, false)?;
        let meta = fs::symlink_metadata(&full).map_err(|_| {
            WorkspaceError::new("not_found", format!("path `{raw_path}` not found"))
        })?;
        if meta.file_type().is_symlink() {
            return Err(WorkspaceError::new(
                "path_escape",
                "symbolic links are not allowed inside the workspace",
            ));
        }
        if self.settings.trash_enabled && !permanent {
            let trash = root.join(TRASH_DIR);
            if !trash.exists() {
                fs::create_dir(&trash)
                    .map_err(|e| WorkspaceError::io("create trash directory", e))?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(&trash, fs::Permissions::from_mode(0o700));
                }
            }
            let basename = rel.rsplit('/').next().unwrap_or(&rel);
            let millis = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            let trash_name = format!("{millis}-{}-{basename}", Uuid::new_v4());
            let trash_full = trash.join(&trash_name);
            fs::rename(&full, &trash_full).map_err(|e| WorkspaceError::io("move to trash", e))?;
            return Ok(json!({
                "path": rel,
                "deleted": true,
                "trashed": true,
                "trash_path": format!("{TRASH_DIR}/{trash_name}"),
            }));
        }
        if meta.is_dir() {
            fs::remove_dir_all(&full).map_err(|e| WorkspaceError::io("delete directory", e))?;
        } else {
            fs::remove_file(&full).map_err(|e| WorkspaceError::io("delete file", e))?;
        }
        Ok(json!({"path": rel, "deleted": true, "trashed": false}))
    }

    fn op_search(
        &self,
        contact_id: Uuid,
        query: &str,
        glob: Option<&str>,
    ) -> WorkspaceResult<Value> {
        let query = query.trim();
        if query.is_empty() {
            return Err(WorkspaceError::new(
                "invalid_args",
                "`query` must not be empty",
            ));
        }
        if query.chars().count() > 256 {
            return Err(WorkspaceError::new("invalid_args", "`query` is too long"));
        }
        if let Some(g) = glob {
            if g.len() > 256 {
                return Err(WorkspaceError::new("invalid_args", "`glob` is too long"));
            }
            if g.contains("..") || g.starts_with('/') || g.contains('\\') {
                return Err(WorkspaceError::new("path_escape", "invalid glob pattern"));
            }
        }
        let (root, _rel, _full) = self.resolve(contact_id, "", true)?;
        let needle = query.to_lowercase();
        let mut matches: Vec<Value> = Vec::new();
        let mut scanned_bytes: u64 = 0;
        let mut truncated = false;
        let mut paths = Vec::new();
        collect_files(&root, "", 0, &mut paths)?;
        paths.sort();
        for file_rel in paths {
            if let Some(g) = glob {
                if !glob_match(g, &file_rel) {
                    continue;
                }
            }
            let Ok((mut file, meta)) = open_beneath_entry(&root, &file_rel, false) else {
                continue;
            };
            if meta.len() > self.settings.max_search_file_bytes {
                continue;
            }
            if scanned_bytes + meta.len() > self.settings.max_search_scan_bytes {
                truncated = true;
                break;
            }
            scanned_bytes += meta.len();
            let limit = self.settings.max_search_file_bytes.saturating_add(1);
            let mut bytes = Vec::new();
            if std::io::Read::by_ref(&mut file)
                .take(limit)
                .read_to_end(&mut bytes)
                .is_err()
            {
                continue;
            }
            if bytes.len() as u64 > self.settings.max_search_file_bytes {
                continue;
            }
            if bytes.contains(&0) {
                continue;
            }
            let text = String::from_utf8_lossy(&bytes);
            for (idx, line) in text.lines().enumerate() {
                if line.to_lowercase().contains(&needle) {
                    if matches.len() >= self.settings.max_search_results {
                        truncated = true;
                        break;
                    }
                    let snippet: String = line.trim().chars().take(MAX_SNIPPET_CHARS).collect();
                    matches.push(json!({
                        "path": file_rel,
                        "line": idx + 1,
                        "text": snippet,
                    }));
                }
            }
            if truncated {
                break;
            }
        }
        Ok(json!({
            "query": query,
            "glob": glob,
            "matches": matches,
            "truncated": truncated,
        }))
    }

    fn op_stat(&self, contact_id: Uuid, raw_path: &str) -> WorkspaceResult<Value> {
        let (root, rel, full) = self.resolve(contact_id, raw_path, true)?;
        let (mut file, meta) = open_beneath_entry(&root, &rel, true)?;
        let kind = if meta.is_dir() {
            "dir"
        } else if meta.is_file() {
            "file"
        } else {
            "other"
        };
        let mut value = json!({
            "path": rel,
            "kind": kind,
            "size": if meta.is_dir() { 0 } else { meta.len() },
            "modified_at": system_time_to_rfc3339(meta.modified().ok()),
        });
        if meta.is_file() {
            let mut hasher = Sha256::new();
            let mut buf = [0u8; 64 * 1024];
            loop {
                let n = file
                    .read(&mut buf)
                    .map_err(|e| WorkspaceError::io("hash file", e))?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            value["sha256"] = json!(hex::encode(hasher.finalize()));
        }
        if meta.is_dir() {
            let mut entries = 0u64;
            if let Ok(rd) = fs::read_dir(&full) {
                for entry in rd.flatten() {
                    if rel.is_empty() && entry.file_name() == TRASH_DIR {
                        continue;
                    }
                    entries += 1;
                }
            }
            value["entries"] = json!(entries);
        }
        Ok(value)
    }

    /// Raw file bytes for owner panel download (text or binary, size-limited).
    pub fn read_file(&self, contact_id: Uuid, raw_path: &str) -> WorkspaceResult<WorkspaceFile> {
        let lock = self.lock_for(contact_id);
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let (root, rel, _full) = self.resolve(contact_id, raw_path, false)?;
        let (mut file, meta) = open_beneath_entry(&root, &rel, false)?;
        if meta.len() > self.settings.max_file_bytes {
            return Err(WorkspaceError::new(
                "too_large",
                format!(
                    "file is {} bytes (download limit {} bytes)",
                    meta.len(),
                    self.settings.max_file_bytes
                ),
            ));
        }
        let mut bytes = Vec::new();
        std::io::Read::by_ref(&mut file)
            .take(self.settings.max_file_bytes.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|e| WorkspaceError::io("read file", e))?;
        if bytes.len() as u64 > self.settings.max_file_bytes {
            return Err(WorkspaceError::new(
                "too_large",
                format!(
                    "file is {} bytes (download limit {} bytes)",
                    bytes.len(),
                    self.settings.max_file_bytes
                ),
            ));
        }
        Ok(WorkspaceFile {
            path: rel,
            size: meta.len(),
            modified_at: system_time_to_rfc3339(meta.modified().ok()),
            bytes,
        })
    }

    /// Owner panel listing: list entries + quota usage.
    pub fn panel_list(
        &self,
        contact_id: Uuid,
        raw_path: &str,
        recursive: bool,
    ) -> WorkspaceResult<Value> {
        let lock = self.lock_for(contact_id);
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut value = self.op_list(contact_id, raw_path, recursive)?;
        let usage = self.usage_locked(contact_id)?;
        value["usage_bytes"] = json!(usage.used_bytes);
        value["quota_bytes"] = json!(usage.quota_bytes);
        value["trash_bytes"] = json!(usage.trash_bytes);
        value["file_count"] = json!(usage.file_count);
        Ok(value)
    }
}

fn system_time_to_rfc3339(t: Option<SystemTime>) -> Option<DateTime<Utc>> {
    t.map(DateTime::<Utc>::from)
}

/// Maps a workspace error to the unified API error envelope (owner panel
/// endpoints); tool execution keeps the raw `{ok:false,error}` JSON instead.
pub fn workspace_error_to_app_error(err: WorkspaceError) -> AppError {
    match err.code.as_str() {
        "not_found" => AppError::NotFound {
            message: err.message,
        },
        "invalid_path"
        | "path_escape"
        | "invalid_args"
        | "unknown_tool"
        | "already_exists"
        | "is_directory"
        | "not_a_directory"
        | "not_a_file"
        | "binary_file"
        | "edit_target_not_found"
        | "edit_ambiguous" => {
            let mut details = serde_json::Map::new();
            details.insert("reason".to_string(), json!(err.code));
            AppError::Validation {
                message: err.message,
                details,
            }
        }
        "too_large" | "quota_exceeded" => AppError::PayloadTooLarge {
            code: "payload_too_large",
            message: err.message,
        },
        _ => AppError::internal(anyhow::anyhow!("workspace error: {}", err)),
    }
}

/// Executes one workspace tool on behalf of a Run (worker internal endpoint)
/// or the owner panel: checks the virtual contact is active, runs the
/// blocking file operation off the async runtime and writes an audit row.
pub async fn execute_tool_audited(
    state: &AppState,
    contact_id: Uuid,
    run_id: Option<Uuid>,
    tool: &str,
    args: Value,
    actor_override: Option<Uuid>,
) -> AppResult<Value> {
    let (vuser, _vc) = state
        .repos
        .virtual_contacts
        .find_virtual_contact(contact_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    if vuser.deleted_at.is_some() {
        return Err(AppError::conflict(
            "virtual_contact_deleted",
            "该账号已注销",
        ));
    }
    let result = if tool == "workspace_send_file" {
        crate::services::reply_media::workspace_send_file_tool(state, contact_id, &args).await
    } else {
        let store = state.workspace.clone();
        let tool_owned = tool.to_string();
        let args_clone = args.clone();
        tokio::task::spawn_blocking(move || {
            store.execute_tool(contact_id, &tool_owned, &args_clone)
        })
        .await
        .map_err(|e| AppError::internal(anyhow::anyhow!("workspace tool task failed: {e}")))?
    };

    let ok = result.get("ok").and_then(Value::as_bool).unwrap_or(false);
    let mut detail = serde_json::Map::new();
    detail.insert("tool".to_string(), json!(tool));
    detail.insert("ok".to_string(), json!(ok));
    if let Some(run_id) = run_id {
        detail.insert("run_id".to_string(), json!(run_id));
    }
    for key in ["path", "from", "to"] {
        if let Some(value) = args.get(key).and_then(Value::as_str) {
            let clipped: String = value.chars().take(256).collect();
            detail.insert(key.to_string(), json!(clipped));
        }
    }
    if !ok {
        if let Some(code) = result.pointer("/error/code") {
            detail.insert("error_code".to_string(), code.clone());
        }
    }
    let actor_id = actor_override.or(vuser.owner_id).unwrap_or(contact_id);
    let now = Utc::now();
    let _ = state
        .repos
        .virtual_contacts
        .append_audit_log(NewAuditLog {
            contact_id,
            actor_id,
            action: tool.to_string(),
            detail: Value::Object(detail),
            created_at: now,
        })
        .await;
    Ok(result)
}

/// Owner panel: list workspace entries + quota usage.
pub async fn panel_list(
    state: &AppState,
    caller: &crate::models::user::User,
    contact_id: Uuid,
    path: &str,
    recursive: bool,
) -> AppResult<Value> {
    crate::services::virtual_contact::owner_guard(state, caller, contact_id).await?;
    let store = state.workspace.clone();
    let path = path.to_string();
    tokio::task::spawn_blocking(move || store.panel_list(contact_id, &path, recursive))
        .await
        .map_err(|e| AppError::internal(anyhow::anyhow!("workspace list task failed: {e}")))?
        .map_err(workspace_error_to_app_error)
}

/// Owner panel: download raw file content (binary-safe, size-limited).
pub async fn panel_download(
    state: &AppState,
    caller: &crate::models::user::User,
    contact_id: Uuid,
    path: &str,
) -> AppResult<WorkspaceFile> {
    crate::services::virtual_contact::owner_guard(state, caller, contact_id).await?;
    let store = state.workspace.clone();
    let path = path.to_string();
    tokio::task::spawn_blocking(move || store.read_file(contact_id, &path))
        .await
        .map_err(|e| AppError::internal(anyhow::anyhow!("workspace download task failed: {e}")))?
        .map_err(workspace_error_to_app_error)
}

/// Owner panel: delete a workspace entry (soft delete to `.trash` by default).
pub async fn panel_delete(
    state: &AppState,
    caller: &crate::models::user::User,
    contact_id: Uuid,
    path: &str,
    permanent: bool,
) -> AppResult<Value> {
    let (vuser, _) =
        crate::services::virtual_contact::owner_guard(state, caller, contact_id).await?;
    if vuser.deleted_at.is_some() {
        return Err(AppError::conflict(
            "virtual_contact_deleted",
            "该账号已注销，控制面写操作被拒绝",
        ));
    }
    execute_tool_audited(
        state,
        contact_id,
        None,
        "workspace_delete",
        json!({"path": path, "permanent": permanent}),
        Some(caller.id),
    )
    .await
}

fn required_str<'a>(
    obj: &'a serde_json::Map<String, Value>,
    key: &str,
) -> WorkspaceResult<&'a str> {
    str_arg(obj, key)?
        .ok_or_else(|| WorkspaceError::new("invalid_args", format!("missing `{key}`")))
}

fn str_arg<'a>(
    obj: &'a serde_json::Map<String, Value>,
    key: &str,
) -> WorkspaceResult<Option<&'a str>> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err(WorkspaceError::new(
            "invalid_args",
            format!("`{key}` must be a string"),
        )),
    }
}

fn bool_arg(obj: &serde_json::Map<String, Value>, key: &str) -> WorkspaceResult<Option<bool>> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(WorkspaceError::new(
            "invalid_args",
            format!("`{key}` must be a boolean"),
        )),
    }
}

fn u64_arg(obj: &serde_json::Map<String, Value>, key: &str) -> WorkspaceResult<Option<u64>> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_u64().map(Some).ok_or_else(|| {
            WorkspaceError::new(
                "invalid_args",
                format!("`{key}` must be a non-negative integer"),
            )
        }),
    }
}

fn read_range_args(obj: &serde_json::Map<String, Value>) -> WorkspaceResult<(u64, Option<u64>)> {
    let mut offset = u64_arg(obj, "offset")?;
    let mut length = u64_arg(obj, "length")?;
    if let Some(Value::Object(range)) = obj.get("range") {
        if offset.is_none() {
            offset = u64_arg(range, "offset")?;
        }
        if length.is_none() {
            length = u64_arg(range, "length")?;
        }
    }
    Ok((offset.unwrap_or(0), length))
}

/// Normalizes and validates a workspace-relative path. Empty / `.` means the
/// workspace root (allowed only by callers that pass `allow_root`).
pub fn normalize_rel_path(raw: &str) -> WorkspaceResult<String> {
    let raw = raw.trim();
    if raw.len() > MAX_PATH_BYTES {
        return Err(WorkspaceError::new("invalid_path", "path is too long"));
    }
    if raw.contains('\0') || raw.contains('\\') {
        return Err(WorkspaceError::new(
            "path_escape",
            "absolute/backslash/NUL paths are not allowed",
        ));
    }
    let without_trailing = raw.trim_end_matches('/');
    if without_trailing.starts_with('/') {
        return Err(WorkspaceError::new(
            "path_escape",
            "absolute paths are not allowed",
        ));
    }
    if without_trailing.is_empty() {
        return Ok(String::new());
    }
    let mut parts: Vec<&str> = Vec::new();
    for comp in without_trailing.split('/') {
        match comp {
            "." => continue,
            ".." => {
                return Err(WorkspaceError::new(
                    "path_escape",
                    "`..` path segments are not allowed",
                ));
            }
            "" => {
                return Err(WorkspaceError::new(
                    "invalid_path",
                    "path contains an empty segment",
                ));
            }
            TRASH_DIR => {
                return Err(WorkspaceError::new(
                    "invalid_path",
                    "`.trash` is a reserved workspace path",
                ));
            }
            other => {
                if other.len() > MAX_COMPONENT_BYTES {
                    return Err(WorkspaceError::new(
                        "invalid_path",
                        "path component is too long",
                    ));
                }
                if other.chars().any(|c| c.is_control()) {
                    return Err(WorkspaceError::new(
                        "invalid_path",
                        "path contains control characters",
                    ));
                }
                parts.push(other);
            }
        }
    }
    if parts.len() > MAX_DEPTH {
        return Err(WorkspaceError::new("invalid_path", "path is too deep"));
    }
    Ok(parts.join("/"))
}

/// Opens a workspace entry by walking components with `openat(..., O_NOFOLLOW)`
/// relative to an already-open parent directory fd. This closes symlink TOCTOU
/// races (an attacker swapping a directory for a symlink makes `openat` fail
/// with `ELOOP` instead of following it). Returns the opened fd + `fstat`
/// metadata; when `allow_dir` is false only regular files are accepted.
#[cfg(unix)]
fn open_beneath_entry(
    root: &Path,
    rel: &str,
    allow_dir: bool,
) -> WorkspaceResult<(fs::File, fs::Metadata)> {
    use std::ffi::CString;
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::io::{AsRawFd, FromRawFd};

    let root_meta =
        fs::symlink_metadata(root).map_err(|e| WorkspaceError::io("stat workspace root", e))?;
    if root_meta.file_type().is_symlink() {
        return Err(WorkspaceError::new(
            "path_escape",
            "symbolic links are not allowed inside the workspace",
        ));
    }
    let root_file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(root)
        .map_err(|e| {
            if e.raw_os_error() == Some(libc::ELOOP) {
                WorkspaceError::new(
                    "path_escape",
                    "symbolic links are not allowed inside the workspace",
                )
            } else {
                WorkspaceError::io("open workspace root", e)
            }
        })?;
    if rel.is_empty() {
        if allow_dir {
            let meta = root_file
                .metadata()
                .map_err(|e| WorkspaceError::io("stat workspace root", e))?;
            return Ok((root_file, meta));
        }
        return Err(WorkspaceError::new(
            "invalid_path",
            "a file path inside the workspace is required",
        ));
    }
    let comps: Vec<&str> = rel.split('/').collect();
    let mut dir = root_file;
    for (idx, comp) in comps.iter().enumerate() {
        let cstr = CString::new(*comp)
            .map_err(|_| WorkspaceError::new("invalid_path", "path contains NUL"))?;
        let last = idx + 1 == comps.len();
        let flags = if last {
            libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NONBLOCK
        } else {
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW
        };
        let fd = unsafe { libc::openat(dir.as_raw_fd(), cstr.as_ptr(), flags) };
        if fd < 0 {
            let err = std::io::Error::last_os_error();
            return Err(match err.raw_os_error() {
                Some(libc::ELOOP) => WorkspaceError::new(
                    "path_escape",
                    "symbolic links are not allowed inside the workspace",
                ),
                Some(libc::ENOENT) => {
                    WorkspaceError::new("not_found", format!("file `{rel}` not found"))
                }
                Some(libc::ENOTDIR) => {
                    WorkspaceError::new("not_a_directory", "path component is not a directory")
                }
                _ => WorkspaceError::io("open workspace entry", err),
            });
        }
        let file = unsafe { fs::File::from_raw_fd(fd) };
        if last {
            let meta = file
                .metadata()
                .map_err(|e| WorkspaceError::io("stat workspace entry", e))?;
            if meta.is_dir() {
                if allow_dir {
                    return Ok((file, meta));
                }
                return Err(WorkspaceError::new("is_directory", "path is a directory"));
            }
            if !meta.file_type().is_file() {
                return Err(WorkspaceError::new(
                    "not_a_file",
                    "path is not a regular file",
                ));
            }
            return Ok((file, meta));
        }
        dir = file;
    }
    Err(WorkspaceError::new(
        "invalid_path",
        "a file path inside the workspace is required",
    ))
}

#[cfg(not(unix))]
fn open_beneath_entry(
    root: &Path,
    rel: &str,
    allow_dir: bool,
) -> WorkspaceResult<(fs::File, fs::Metadata)> {
    let full = if rel.is_empty() {
        root.to_path_buf()
    } else {
        root.join(rel)
    };
    let meta = fs::symlink_metadata(&full)
        .map_err(|_| WorkspaceError::new("not_found", format!("file `{rel}` not found")))?;
    if meta.file_type().is_symlink() {
        return Err(WorkspaceError::new(
            "path_escape",
            "symbolic links are not allowed inside the workspace",
        ));
    }
    if meta.is_dir() {
        if !allow_dir {
            return Err(WorkspaceError::new("is_directory", "path is a directory"));
        }
    } else if !meta.is_file() {
        return Err(WorkspaceError::new(
            "not_a_file",
            "path is not a regular file",
        ));
    }
    let file = fs::File::open(&full).map_err(|e| WorkspaceError::io("open file", e))?;
    Ok((file, meta))
}

fn check_no_symlinks(root: &Path, rel: &str) -> WorkspaceResult<()> {
    if rel.is_empty() {
        return Ok(());
    }
    let comps: Vec<&str> = rel.split('/').collect();
    let mut cur = root.to_path_buf();
    for (idx, comp) in comps.iter().enumerate() {
        cur.push(comp);
        match fs::symlink_metadata(&cur) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(WorkspaceError::new(
                        "path_escape",
                        "symbolic links are not allowed inside the workspace",
                    ));
                }
                if idx + 1 < comps.len() && !meta.is_dir() {
                    return Err(WorkspaceError::new(
                        "not_a_directory",
                        "path component is not a directory",
                    ));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
            Err(e) => return Err(WorkspaceError::io("stat workspace path", e)),
        }
    }
    Ok(())
}

fn write_atomic(full: &Path, bytes: &[u8]) -> WorkspaceResult<()> {
    let parent = full
        .parent()
        .ok_or_else(|| WorkspaceError::new("invalid_path", "path has no parent"))?;
    let tmp = parent.join(format!(".tmp-{}", Uuid::new_v4()));
    {
        let mut file =
            fs::File::create(&tmp).map_err(|e| WorkspaceError::io("create temp file", e))?;
        if let Err(e) = file.write_all(bytes) {
            let _ = fs::remove_file(&tmp);
            return Err(WorkspaceError::io("write temp file", e));
        }
    }
    if let Err(e) = fs::rename(&tmp, full) {
        let _ = fs::remove_file(&tmp);
        return Err(WorkspaceError::io("replace workspace file", e));
    }
    Ok(())
}

fn collect_entries(
    dir: &Path,
    rel_prefix: &str,
    recursive: bool,
    depth: usize,
    limit: usize,
    out: &mut Vec<Value>,
    truncated: &mut bool,
) -> WorkspaceResult<()> {
    if depth > MAX_DEPTH {
        *truncated = true;
        return Ok(());
    }
    let rd = fs::read_dir(dir).map_err(|e| WorkspaceError::io("read workspace directory", e))?;
    let mut items: Vec<(String, PathBuf)> = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        items.push((name, entry.path()));
    }
    items.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, path) in items {
        if depth == 0 && name == TRASH_DIR {
            continue;
        }
        if out.len() >= limit {
            *truncated = true;
            return Ok(());
        }
        let meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        let rel = if rel_prefix.is_empty() {
            name.clone()
        } else {
            format!("{rel_prefix}/{name}")
        };
        let kind = if meta.file_type().is_symlink() {
            "symlink"
        } else if meta.is_dir() {
            "dir"
        } else if meta.is_file() {
            "file"
        } else {
            "other"
        };
        out.push(json!({
            "path": rel,
            "name": name,
            "kind": kind,
            "size": if meta.is_file() { meta.len() } else { 0 },
            "modified_at": system_time_to_rfc3339(meta.modified().ok()),
        }));
        if recursive && kind == "dir" {
            collect_entries(&path, &rel, true, depth + 1, limit, out, truncated)?;
        }
    }
    Ok(())
}

fn collect_files(
    dir: &Path,
    rel_prefix: &str,
    depth: usize,
    out: &mut Vec<String>,
) -> WorkspaceResult<()> {
    if depth > MAX_DEPTH {
        return Ok(());
    }
    let rd = fs::read_dir(dir).map_err(|e| WorkspaceError::io("read workspace directory", e))?;
    let mut items: Vec<(String, PathBuf)> = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        items.push((name, entry.path()));
    }
    items.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, path) in items {
        if depth == 0 && name == TRASH_DIR {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let rel = if rel_prefix.is_empty() {
            name.clone()
        } else {
            format!("{rel_prefix}/{name}")
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_files(&path, &rel, depth + 1, out)?;
        } else if meta.is_file() {
            out.push(rel);
        }
    }
    Ok(())
}

fn walk_usage(
    dir: &Path,
    trash_dir: &Path,
    total: &mut u64,
    trash: &mut u64,
    files: &mut u64,
) -> WorkspaceResult<()> {
    let rd = fs::read_dir(dir).map_err(|e| WorkspaceError::io("read workspace directory", e))?;
    let mut items: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    items.sort();
    for path in items {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let in_trash = path.starts_with(trash_dir);
        if meta.is_dir() {
            walk_usage(&path, trash_dir, total, trash, files)?;
        } else if meta.is_file() {
            let size = meta.len();
            *total = total.saturating_add(size);
            *files += 1;
            if in_trash {
                *trash = trash.saturating_add(size);
            }
        }
    }
    Ok(())
}

fn glob_match(pattern: &str, path: &str) -> bool {
    let pat: Vec<char> = pattern.chars().collect();
    let txt: Vec<char> = path.chars().collect();
    glob_match_inner(&pat, &txt)
}

fn glob_match_inner(pat: &[char], txt: &[char]) -> bool {
    if pat.is_empty() {
        return txt.is_empty();
    }
    match pat[0] {
        '*' => {
            if pat.get(1) == Some(&'*') {
                let mut rest = &pat[2..];
                if rest.first() == Some(&'/') {
                    rest = &rest[1..];
                }
                if glob_match_inner(rest, txt) {
                    return true;
                }
                for i in 0..txt.len() {
                    if glob_match_inner(rest, &txt[i + 1..]) {
                        return true;
                    }
                }
                false
            } else {
                if glob_match_inner(&pat[1..], txt) {
                    return true;
                }
                for i in 0..txt.len() {
                    if txt[i] == '/' {
                        break;
                    }
                    if glob_match_inner(&pat[1..], &txt[i + 1..]) {
                        return true;
                    }
                }
                false
            }
        }
        '?' => !txt.is_empty() && txt[0] != '/' && glob_match_inner(&pat[1..], &txt[1..]),
        c => !txt.is_empty() && txt[0] == c && glob_match_inner(&pat[1..], &txt[1..]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (WorkspaceStore, Uuid, PathBuf) {
        let root = std::env::temp_dir().join(format!("zakchat-ws-unit-{}", Uuid::new_v4()));
        let store = WorkspaceStore::new(WorkspaceSettings::for_root(&root));
        let contact = Uuid::new_v4();
        (store, contact, root)
    }

    fn call(store: &WorkspaceStore, contact: Uuid, tool: &str, args: Value) -> Value {
        store.execute_tool(contact, tool, &args)
    }

    #[test]
    fn file_crud_search_stat_and_trash() {
        let (store, c, root) = store();
        assert_eq!(
            call(&store, c, "workspace_mkdir", json!({"path": "notes"}))["output"]["created"],
            true
        );
        // mkdir is idempotent
        assert_eq!(
            call(&store, c, "workspace_mkdir", json!({"path": "notes"}))["output"]["created"],
            false
        );

        let w = call(
            &store,
            c,
            "workspace_write",
            json!({"path": "notes/todo.md", "content": "line one\nTODO: buy milk\n"}),
        );
        assert_eq!(w["ok"], true, "{w}");
        assert_eq!(w["output"]["bytes"], 24);
        let w2 = call(
            &store,
            c,
            "workspace_write",
            json!({"path": "notes/todo.md", "content": "TODO: ship it\n", "append": true}),
        );
        assert_eq!(w2["ok"], true, "{w2}");

        let r = call(
            &store,
            c,
            "workspace_read",
            json!({"path": "notes/todo.md"}),
        );
        assert_eq!(r["ok"], true, "{r}");
        let content = r["output"]["content"].as_str().unwrap();
        assert!(content.contains("buy milk") && content.contains("ship it"));
        assert_eq!(r["output"]["truncated"], false);

        // Range read (both `range` object and offset/length forms).
        let r2 = call(
            &store,
            c,
            "workspace_read",
            json!({"path": "notes/todo.md", "range": {"offset": 0, "length": 8}}),
        );
        assert_eq!(r2["output"]["content"], "line one");
        assert_eq!(r2["output"]["truncated"], true);

        // Edit: ambiguous unless replace_all; missing target is explicit.
        let amb = call(
            &store,
            c,
            "workspace_edit",
            json!({"path": "notes/todo.md", "old": "TODO", "new": "DONE"}),
        );
        assert_eq!(amb["ok"], false);
        assert_eq!(amb["error"]["code"], "edit_ambiguous");
        let ed = call(
            &store,
            c,
            "workspace_edit",
            json!({"path": "notes/todo.md", "old": "include", "new": "x"}),
        );
        assert_eq!(ed["ok"], false);
        assert_eq!(ed["error"]["code"], "edit_target_not_found");
        let ed = call(
            &store,
            c,
            "workspace_edit",
            json!({"path": "notes/todo.md", "old": "TODO", "new": "DONE", "replace_all": true}),
        );
        assert_eq!(ed["ok"], true, "{ed}");
        assert_eq!(ed["output"]["replaced"], 2);

        // Search with glob.
        let s = call(
            &store,
            c,
            "workspace_search",
            json!({"query": "done", "glob": "**/*.md"}),
        );
        assert_eq!(s["ok"], true, "{s}");
        assert_eq!(s["output"]["matches"].as_array().unwrap().len(), 2);
        assert_eq!(s["output"]["matches"][0]["path"], "notes/todo.md");
        let s2 = call(
            &store,
            c,
            "workspace_search",
            json!({"query": "done", "glob": "*.txt"}),
        );
        assert_eq!(s2["output"]["matches"].as_array().unwrap().len(), 0);

        // Stat + sha.
        let st = call(
            &store,
            c,
            "workspace_stat",
            json!({"path": "notes/todo.md"}),
        );
        assert_eq!(st["output"]["kind"], "file");
        assert_eq!(st["output"]["sha256"].as_str().unwrap().len(), 64);

        // List recursive hides .trash, lists dirs/files.
        let l = call(
            &store,
            c,
            "workspace_list",
            json!({"path": "", "recursive": true}),
        );
        assert_eq!(l["ok"], true, "{l}");
        let paths: Vec<&str> = l["output"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["path"].as_str().unwrap())
            .collect();
        assert!(
            paths.contains(&"notes") && paths.contains(&"notes/todo.md"),
            "{paths:?}"
        );

        // Move/rename.
        let mv = call(
            &store,
            c,
            "workspace_move",
            json!({"from": "notes/todo.md", "to": "notes/renamed.md"}),
        );
        assert_eq!(mv["ok"], true, "{mv}");
        assert_eq!(
            call(
                &store,
                c,
                "workspace_stat",
                json!({"path": "notes/todo.md"})
            )["error"]["code"],
            "not_found"
        );
        let mv_same = call(
            &store,
            c,
            "workspace_move",
            json!({"from": "notes/renamed.md", "to": "notes/renamed.md"}),
        );
        assert_eq!(mv_same["error"]["code"], "invalid_args");

        // Soft delete moves to .trash; hidden from list/search; quota counts trash.
        let del = call(
            &store,
            c,
            "workspace_delete",
            json!({"path": "notes/renamed.md"}),
        );
        assert_eq!(del["ok"], true, "{del}");
        assert_eq!(del["output"]["trashed"], true);
        assert!(del["output"]["trash_path"]
            .as_str()
            .unwrap()
            .starts_with(".trash/"));
        let l = call(
            &store,
            c,
            "workspace_list",
            json!({"path": "", "recursive": true}),
        );
        assert!(l["output"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| !e["path"].as_str().unwrap().contains("renamed.md")));
        let usage = store.usage(c).unwrap();
        assert!(usage.trash_bytes > 0);

        // Permanent delete removes the file.
        let _ = call(
            &store,
            c,
            "workspace_write",
            json!({"path": "notes/temp.txt", "content": "temp"}),
        );
        let del3 = call(
            &store,
            c,
            "workspace_delete",
            json!({"path": "notes/temp.txt", "permanent": true}),
        );
        assert_eq!(del3["output"]["trashed"], false);
        assert!(!root.join(c.to_string()).join("notes/temp.txt").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn path_escape_absolute_parent_reserved_and_symlink_are_rejected() {
        let (store, c, root) = store();
        fs::create_dir_all(root.join(c.to_string())).unwrap();
        let outside = root.join("outside-secret");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("secret.txt"), "top secret").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, root.join(c.to_string()).join("link")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(
            outside.join("secret.txt"),
            root.join(c.to_string()).join("secret-link"),
        )
        .unwrap();

        for (tool, args) in [
            (
                "workspace_read",
                json!({"path": "../outside-secret/secret.txt"}),
            ),
            ("workspace_read", json!({"path": "/etc/passwd"})),
            ("workspace_read", json!({"path": "a/../../etc/passwd"})),
            ("workspace_write", json!({"path": "/tmp/x", "content": "x"})),
            ("workspace_write", json!({"path": "../x", "content": "x"})),
            ("workspace_list", json!({"path": ".."})),
            ("workspace_delete", json!({"path": "/etc/passwd"})),
            ("workspace_mkdir", json!({"path": "../evil"})),
            ("workspace_move", json!({"from": "a", "to": "/tmp/b"})),
            (
                "workspace_search",
                json!({"query": "x", "glob": "../*.txt"}),
            ),
        ] {
            let resp = call(&store, c, tool, args.clone());
            assert_eq!(resp["ok"], false, "{tool} {args} -> {resp}");
            assert_eq!(
                resp["error"]["code"], "path_escape",
                "{tool} {args} -> {resp}"
            );
        }

        // Symlink escape: both directory link and file link are rejected, never followed.
        #[cfg(unix)]
        {
            let r1 = call(
                &store,
                c,
                "workspace_read",
                json!({"path": "link/secret.txt"}),
            );
            assert_eq!(r1["error"]["code"], "path_escape", "{r1}");
            let r2 = call(&store, c, "workspace_read", json!({"path": "secret-link"}));
            assert_eq!(r2["error"]["code"], "path_escape", "{r2}");
            let r3 = call(
                &store,
                c,
                "workspace_write",
                json!({"path": "link/new.txt", "content": "x"}),
            );
            assert_eq!(r3["error"]["code"], "path_escape", "{r3}");
            let r4 = call(
                &store,
                c,
                "workspace_list",
                json!({"path": "", "recursive": true}),
            );
            assert_eq!(r4["ok"], true);
            // Symlinks are listed as symlink kind and never followed.
            assert!(r4["output"]["entries"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["path"] == "link" && e["kind"] == "symlink"));
            assert!(!root.join("outside-secret/new.txt").exists());
        }

        // Reserved trash path and malformed paths.
        let t = call(&store, c, "workspace_read", json!({"path": ".trash/x"}));
        assert_eq!(t["error"]["code"], "invalid_path");
        let b = call(
            &store,
            c,
            "workspace_write",
            json!({"path": "a\\b", "content": "x"}),
        );
        assert_eq!(b["error"]["code"], "path_escape");
        let empty = call(&store, c, "workspace_read", json!({"path": ""}));
        assert_eq!(empty["error"]["code"], "invalid_path");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn size_read_limits_quota_and_binary_detection() {
        let root = std::env::temp_dir().join(format!("zakchat-ws-limits-{}", Uuid::new_v4()));
        let mut settings = WorkspaceSettings::for_root(&root);
        settings.max_file_bytes = 64;
        settings.max_read_bytes = 16;
        settings.quota_bytes = 80;
        let store = WorkspaceStore::new(settings);
        let c = Uuid::new_v4();

        let big = call(
            &store,
            c,
            "workspace_write",
            json!({"path": "big.txt", "content": "x".repeat(65)}),
        );
        assert_eq!(big["error"]["code"], "too_large");

        let ok = call(
            &store,
            c,
            "workspace_write",
            json!({"path": "a.txt", "content": "0123456789abcdefXYZ"}),
        );
        assert_eq!(ok["ok"], true, "{ok}");
        let read = call(&store, c, "workspace_read", json!({"path": "a.txt"}));
        assert_eq!(read["output"]["content"], "0123456789abcdef");
        assert_eq!(read["output"]["truncated"], true);
        assert_eq!(read["output"]["offset"], 0);

        // Quota: 19 bytes used; adding 62 bytes exceeds 80.
        let over = call(
            &store,
            c,
            "workspace_write",
            json!({"path": "b.txt", "content": "y".repeat(62)}),
        );
        assert_eq!(over["error"]["code"], "quota_exceeded", "{over}");
        // Replacing a file with 64 bytes is allowed by delta accounting.
        let replace = call(
            &store,
            c,
            "workspace_write",
            json!({"path": "a.txt", "content": "z".repeat(64)}),
        );
        assert_eq!(replace["ok"], true, "{replace}");
        let usage = store.usage(c).unwrap();
        assert_eq!(usage.used_bytes, 64);

        // Binary read is rejected; raw download still works.
        fs::write(root.join(c.to_string()).join("raw.bin"), [0u8, 1, 2, 3]).unwrap();
        let read_bin = call(&store, c, "workspace_read", json!({"path": "raw.bin"}));
        assert_eq!(read_bin["error"]["code"], "binary_file");
        let raw = store.read_file(c, "raw.bin").unwrap();
        assert_eq!(raw.bytes, vec![0u8, 1, 2, 3]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn delete_contact_workspace_removes_directory_and_persists_across_store_instances() {
        let root = std::env::temp_dir().join(format!("zakchat-ws-persist-{}", Uuid::new_v4()));
        let c = Uuid::new_v4();
        {
            let store = WorkspaceStore::new(WorkspaceSettings::for_root(&root));
            let w = call(
                &store,
                c,
                "workspace_write",
                json!({"path": "notes/persist.md", "content": "survives restart"}),
            );
            assert_eq!(w["ok"], true, "{w}");
        }
        // Fresh store instance (simulates worker/container restart) sees the same file.
        let store2 = WorkspaceStore::new(WorkspaceSettings::for_root(&root));
        let r = call(
            &store2,
            c,
            "workspace_read",
            json!({"path": "notes/persist.md"}),
        );
        assert_eq!(r["output"]["content"], "survives restart");
        store2.delete_contact_workspace(c).unwrap();
        assert!(!root.join(c.to_string()).exists());
        let _ = fs::remove_dir_all(&root);
    }
}
