//! 小文件字节读写：文件型字段（密钥库等二进制）在前后端之间以 base64 往来。
//!
//! 读入时限制大小——超出直接报错而非截断，截断的文件是坏文件；
//! 写回时按用途固定权限：Unix 下私密文件 0600 且从创建起生效，避免「先写后 chmod」的暴露窗口。
//! SSH 密钥导出（`ssh_key::write_file`）也复用这里的写入。

use std::io::Write;
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;

use crate::errors::{AppError, AppResult};

/// 文件型字段单文件大小上限：密钥库 / 证书都只有几 KB，512 KiB 足够宽裕，又防把密码库撑成网盘
pub const FILE_FIELD_MAX_BYTES: u64 = 512 * 1024;

/// 读到的文件：name 取路径末段（前端回显 + 导出默认名），data 为标准 base64（带 padding）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FileBytes {
    pub name: String,
    pub size: u64,
    pub data: String,
}

/// 当前用户家目录（Windows 取 USERPROFILE）
pub fn home_dir() -> AppResult<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .ok_or_else(|| AppError::Other("无法确定家目录".into()))
}

/// 读文件为 base64；只接受常规文件，超过 FILE_FIELD_MAX_BYTES 报错
pub fn read_as_base64(path: &Path) -> AppResult<FileBytes> {
    read_as_base64_with_limit(path, FILE_FIELD_MAX_BYTES)
}

fn read_as_base64_with_limit(path: &Path, max_bytes: u64) -> AppResult<FileBytes> {
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() {
        return Err(AppError::Invalid("不是常规文件".into()));
    }
    if meta.len() > max_bytes {
        return Err(AppError::Invalid(format!(
            "文件超过 {} KiB 上限",
            max_bytes / 1024
        )));
    }
    let bytes = std::fs::read(path)?;
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(FileBytes {
        name,
        size: bytes.len() as u64,
        data: B64.encode(bytes),
    })
}

/// base64 解码后写入 path（创建 / 覆盖），返回写入字节数
pub fn write_base64(path: &Path, data: &str, secret: bool) -> AppResult<u64> {
    let bytes = B64
        .decode(data.trim())
        .map_err(|e| AppError::Invalid(format!("文件内容不是有效的 base64: {e}")))?;
    let n = bytes.len() as u64;
    write_bytes(path, &bytes, secret)?;
    Ok(n)
}

/// 写字节到 path（创建 / 覆盖）；Unix 下私密文件 0600（仅本人可读）、公开文件 0644
pub fn write_bytes(path: &Path, bytes: &[u8], secret: bool) -> AppResult<()> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(if secret { 0o600 } else { 0o644 });
    }
    #[cfg(not(unix))]
    let _ = secret;
    let mut f = opts.open(path)?;
    f.write_all(bytes)?;
    #[cfg(unix)]
    if !secret {
        // mode 只在新建时生效；覆盖已有文件时把可能过严的权限放回 0644
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zhmm-filebytes-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(tag)
    }

    #[test]
    fn read_as_base64_roundtrip_keeps_name_and_size() {
        let path = temp_path("release.jks");
        let bytes: Vec<u8> = (0..=255u8).chain([0xFE, 0xED, 0xFE, 0xED]).collect();
        std::fs::write(&path, &bytes).unwrap();
        let got = read_as_base64(&path).unwrap();
        assert_eq!(got.name, "release.jks");
        assert_eq!(got.size, bytes.len() as u64);
        assert_eq!(B64.decode(&got.data).unwrap(), bytes);
    }

    #[test]
    fn read_rejects_oversize_and_directory() {
        let path = temp_path("big.bin");
        std::fs::write(&path, [0u8; 65]).unwrap();
        let err = read_as_base64_with_limit(&path, 64).unwrap_err();
        assert!(
            matches!(err, AppError::Invalid(ref m) if m.contains("上限")),
            "{err:?}"
        );

        let dir = temp_path("dir");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(matches!(read_as_base64(&dir), Err(AppError::Invalid(_))));
    }

    #[test]
    fn write_base64_roundtrip_and_permissions() {
        let path = temp_path("out.jks");
        let data = B64.encode([1, 2, 3, 4, 5]);
        let n = write_base64(&path, &data, true).unwrap();
        assert_eq!(n, 5);
        assert_eq!(std::fs::read(&path).unwrap(), vec![1, 2, 3, 4, 5]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "私密文件应为 0600");
        }
    }

    #[test]
    fn write_base64_rejects_garbage_without_touching_disk() {
        let path = temp_path("garbage.bin");
        let err = write_base64(&path, "not*base64*", true).unwrap_err();
        assert!(
            matches!(err, AppError::Invalid(ref m) if m.contains("base64")),
            "{err:?}"
        );
        assert!(!path.exists(), "解码失败不该落盘");
    }
}
