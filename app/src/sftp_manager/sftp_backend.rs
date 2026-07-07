//! SFTP 后端操作抽象层
//!
//! 定义 SftpBackend trait，将 UI 层与协议层解耦。
//! LiveSftpBackend 委托给真实 SFTP 连接，InMemorySftpBackend 使用本地File系统用于测试。
//! author: logic
//! date: 2026-05-30

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use dunce;

use super::sftp_ops::{self, ProgressCallback, SftpOpsError};
use super::types::{FileEntry, FileEntryType};

/// SFTP 后端操作抽象，用于解耦 UI 层与协议层
pub trait SftpBackend: Send + Sync {
    /// 列出Directory内容，返回File条目列表
    fn list_dir(&self, path: &Path) -> Result<Vec<FileEntry>, SftpOpsError>;

    /// Delete远程File
    fn delete_file(&self, path: &Path) -> Result<(), SftpOpsError>;

    /// 递归Delete远程Directory
    fn delete_dir_recursive(&self, path: &Path) -> Result<(), SftpOpsError>;

    /// Create远程Directory
    fn create_dir(&self, path: &Path) -> Result<(), SftpOpsError>;

    /// Rename远程File或Directory
    fn rename(&self, old_path: &Path, new_path: &Path) -> Result<(), SftpOpsError>;

    /// 解析真实Path
    fn realpath(&self, path: &Path) -> Result<PathBuf, SftpOpsError>;

    /// 获取File/Directory详情
    #[allow(dead_code)]
    fn stat(&self, path: &Path) -> Result<FileEntry, SftpOpsError>;

    /// 流式上传本地File到远程
    fn upload_file(
        &self,
        local_path: &Path,
        remote_path: &Path,
        progress_cb: Option<&ProgressCallback>,
        cancel_flag: Option<&AtomicBool>,
    ) -> Result<(), SftpOpsError>;

    /// 流式Download远程File到本地
    fn download_file(
        &self,
        remote_path: &Path,
        local_path: &Path,
        progress_cb: Option<&ProgressCallback>,
        cancel_flag: Option<&AtomicBool>,
    ) -> Result<(), SftpOpsError>;
}

// ============================================================
// LiveSftpBackend — 委托给真实 SFTP 连接
// ============================================================

/// 真实 SFTP 后端，包装 warp_sftp::Sftp
pub struct LiveSftpBackend {
    sftp: warp_sftp::Sftp,
}

impl LiveSftpBackend {
    /// 从 Sftp 实例Create后端
    pub fn new(sftp: warp_sftp::Sftp) -> Self {
        Self { sftp }
    }

    /// 获取内部 Sftp 引用（用于 connect_to_server 中 realpath 调用）
    #[allow(dead_code)]
    pub fn inner(&self) -> &warp_sftp::Sftp {
        &self.sftp
    }
}

impl SftpBackend for LiveSftpBackend {
    fn list_dir(&self, path: &Path) -> Result<Vec<FileEntry>, SftpOpsError> {
        sftp_ops::list_dir(&self.sftp, path)
    }

    fn delete_file(&self, path: &Path) -> Result<(), SftpOpsError> {
        sftp_ops::delete_file(&self.sftp, path)
    }

    fn delete_dir_recursive(&self, path: &Path) -> Result<(), SftpOpsError> {
        sftp_ops::delete_dir_recursive(&self.sftp, path)
    }

    fn create_dir(&self, path: &Path) -> Result<(), SftpOpsError> {
        sftp_ops::create_dir(&self.sftp, path)
    }

    fn rename(&self, old_path: &Path, new_path: &Path) -> Result<(), SftpOpsError> {
        sftp_ops::rename(&self.sftp, old_path, new_path)
    }

    fn realpath(&self, path: &Path) -> Result<PathBuf, SftpOpsError> {
        self.sftp
            .realpath(path)
            .map_err(|e| SftpOpsError::Operation(e.to_string()))
    }

    fn stat(&self, path: &Path) -> Result<FileEntry, SftpOpsError> {
        let metadata = self.sftp.stat(path)?;
        let file_type = match metadata.file_type {
            warp_sftp::types::FileType::Dir => FileEntryType::Directory,
            warp_sftp::types::FileType::File => FileEntryType::File,
            warp_sftp::types::FileType::Symlink => FileEntryType::Symlink,
            warp_sftp::types::FileType::Other => FileEntryType::Other,
        };
        let modified = metadata.modified.map(|t| {
            let datetime: chrono::DateTime<chrono::Local> = t.into();
            datetime.format("%Y-%m-%d %H:%M").to_string()
        });
        let perms = &metadata.permissions;
        let owner = sftp_ops::bool_to_rwx(perms.owner_read, perms.owner_write, perms.owner_exec);
        let group = sftp_ops::bool_to_rwx(perms.group_read, perms.group_write, perms.group_exec);
        let other = sftp_ops::bool_to_rwx(perms.other_read, perms.other_write, perms.other_exec);
        let permissions = Some(format!("{owner}{group}{other}"));
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        Ok(FileEntry {
            name,
            path: path.to_path_buf(),
            file_type,
            size: metadata.size,
            modified,
            permissions,
        })
    }

    fn upload_file(
        &self,
        local_path: &Path,
        remote_path: &Path,
        progress_cb: Option<&ProgressCallback>,
        cancel_flag: Option<&AtomicBool>,
    ) -> Result<(), SftpOpsError> {
        static NEVER_CANCEL: AtomicBool = AtomicBool::new(false);
        let flag = cancel_flag.unwrap_or(&NEVER_CANCEL);
        sftp_ops::upload_file_streaming(&self.sftp, local_path, remote_path, progress_cb, flag)
    }

    fn download_file(
        &self,
        remote_path: &Path,
        local_path: &Path,
        progress_cb: Option<&ProgressCallback>,
        cancel_flag: Option<&AtomicBool>,
    ) -> Result<(), SftpOpsError> {
        static NEVER_CANCEL: AtomicBool = AtomicBool::new(false);
        let flag = cancel_flag.unwrap_or(&NEVER_CANCEL);
        sftp_ops::download_file_streaming(&self.sftp, remote_path, local_path, progress_cb, flag)
    }
}

// ============================================================
// InMemorySftpBackend — 基于本地File系统的测试实现
// ============================================================

/// 基于内存（本地临时Directory）的 SFTP 后端，用于测试
pub struct InMemorySftpBackend {
    /// 根Directory，模拟远程File系统的根
    root: PathBuf,
}

impl InMemorySftpBackend {
    /// Create新的内存后端，使用指定Directory作为根
    #[allow(dead_code)]
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// 获取根DirectoryPath
    #[allow(dead_code)]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 将"远程"Path映射到本地绝对Path
    ///
    /// 远程Path以 / 开头，映射到 root 下的相对Path。
    fn to_local(&self, remote_path: &Path) -> PathBuf {
        let relative = remote_path.strip_prefix("/").unwrap_or(remote_path);
        self.root.join(relative)
    }

    /// 将本地Path转换为"远程"Path
    fn to_remote(&self, local_path: &Path) -> PathBuf {
        match local_path.strip_prefix(&self.root) {
            Ok(rel) => {
                if rel.as_os_str().is_empty() {
                    PathBuf::from("/")
                } else {
                    PathBuf::from("/").join(rel)
                }
            }
            Err(_) => PathBuf::from("/").join(local_path),
        }
    }

    /// 从 std::fs::Metadata 构建 FileEntry
    fn metadata_to_entry(
        &self,
        name: String,
        local_path: &Path,
        meta: &std::fs::Metadata,
    ) -> FileEntry {
        let file_type = if meta.is_symlink() {
            FileEntryType::Symlink
        } else if meta.is_dir() {
            FileEntryType::Directory
        } else {
            FileEntryType::File
        };
        let modified = meta.modified().ok().map(|t| {
            let datetime: chrono::DateTime<chrono::Local> = t.into();
            datetime.format("%Y-%m-%d %H:%M").to_string()
        });
        FileEntry {
            name,
            path: self.to_remote(local_path),
            file_type,
            size: if meta.is_dir() { 0 } else { meta.len() },
            modified,
            permissions: None,
        }
    }
}

impl SftpBackend for InMemorySftpBackend {
    fn list_dir(&self, path: &Path) -> Result<Vec<FileEntry>, SftpOpsError> {
        let local = self.to_local(path);
        let p = path.display();
        let entries = fs::read_dir(&local)
            .map_err(|e| SftpOpsError::Operation(format!("Failed to list directory {p}: {e}")))?;

        let mut result = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| {
                SftpOpsError::Operation(format!("Failed to read directory entry: {e}"))
            })?;
            let name = entry.file_name().to_string_lossy().to_string();
            // 过滤 . 和 ..
            if name == "." || name == ".." {
                continue;
            }
            let meta = fs::symlink_metadata(entry.path())
                .map_err(|e| SftpOpsError::Operation(format!("Failed to read metadata: {e}")))?;
            result.push(self.metadata_to_entry(name, &entry.path(), &meta));
        }

        Ok(result)
    }

    fn delete_file(&self, path: &Path) -> Result<(), SftpOpsError> {
        let local = self.to_local(path);
        let p = path.display();
        fs::remove_file(&local)
            .map_err(|e| SftpOpsError::Operation(format!("DeleteFileFailed {p}: {e}")))
    }

    fn delete_dir_recursive(&self, path: &Path) -> Result<(), SftpOpsError> {
        let local = self.to_local(path);
        let p = path.display();
        fs::remove_dir_all(&local).map_err(|e| {
            SftpOpsError::Operation(format!("Failed to delete directory recursively {p}: {e}"))
        })
    }

    fn create_dir(&self, path: &Path) -> Result<(), SftpOpsError> {
        let local = self.to_local(path);
        let p = path.display();
        fs::create_dir(&local)
            .map_err(|e| SftpOpsError::Operation(format!("CreateDirectoryFailed {p}: {e}")))
    }

    fn rename(&self, old_path: &Path, new_path: &Path) -> Result<(), SftpOpsError> {
        let old_local = self.to_local(old_path);
        let new_local = self.to_local(new_path);
        fs::rename(&old_local, &new_local).map_err(|e| {
            SftpOpsError::Operation(format!(
                "Rename failed {} -> {}: {e}",
                old_path.display(),
                new_path.display()
            ))
        })
    }

    fn realpath(&self, path: &Path) -> Result<PathBuf, SftpOpsError> {
        let local = self.to_local(path);
        let p = path.display();
        let canonical = dunce::canonicalize(&local)
            .map_err(|e| SftpOpsError::Operation(format!("Failed to resolve path {p}: {e}")))?;
        Ok(self.to_remote(&canonical))
    }

    fn stat(&self, path: &Path) -> Result<FileEntry, SftpOpsError> {
        let local = self.to_local(path);
        let p = path.display();
        let meta = fs::symlink_metadata(&local)
            .map_err(|e| SftpOpsError::Operation(format!("Failed to stat file {p}: {e}")))?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        Ok(self.metadata_to_entry(name, &local, &meta))
    }

    fn upload_file(
        &self,
        local_path: &Path,
        remote_path: &Path,
        _progress_cb: Option<&ProgressCallback>,
        _cancel_flag: Option<&AtomicBool>,
    ) -> Result<(), SftpOpsError> {
        let dest = self.to_local(remote_path);
        // 确保父Directory存在
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| SftpOpsError::LocalIo(format!("CreateDirectoryFailed: {e}")))?;
        }
        fs::copy(local_path, &dest)
            .map_err(|e| SftpOpsError::LocalIo(format!("Upload failed: {e}")))?;
        Ok(())
    }

    fn download_file(
        &self,
        remote_path: &Path,
        local_path: &Path,
        _progress_cb: Option<&ProgressCallback>,
        _cancel_flag: Option<&AtomicBool>,
    ) -> Result<(), SftpOpsError> {
        let src = self.to_local(remote_path);
        // 确保本地父Directory存在
        if let Some(parent) = local_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| SftpOpsError::LocalIo(format!("CreateDirectoryFailed: {e}")))?;
        }
        let mut src_file = fs::File::open(&src)
            .map_err(|e| SftpOpsError::LocalIo(format!("Failed to open remote file: {e}")))?;
        let mut dest_file = fs::File::create(local_path)
            .map_err(|e| SftpOpsError::LocalIo(format!("Failed to create local file: {e}")))?;

        // 分块复制以模拟流式Transfers
        const CHUNK_SIZE: usize = 32 * 1024;
        let mut buf = vec![0u8; CHUNK_SIZE];
        loop {
            let n = src_file
                .read(&mut buf)
                .map_err(|e| SftpOpsError::LocalIo(format!("Read failed: {e}")))?;
            if n == 0 {
                break;
            }
            dest_file
                .write_all(&buf[..n])
                .map_err(|e| SftpOpsError::LocalIo(format!("Write failed: {e}")))?;
        }
        dest_file
            .flush()
            .map_err(|e| SftpOpsError::LocalIo(format!("Flush failed: {e}")))?;
        Ok(())
    }
}

/// Create Arc<dyn SftpBackend> 的便捷方法
impl InMemorySftpBackend {
    /// Create并包装为 Arc<dyn SftpBackend>
    #[allow(dead_code)]
    pub fn into_backend(self) -> Arc<dyn SftpBackend> {
        Arc::new(self)
    }
}
