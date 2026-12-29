//! SSH 密钥：私钥文件读入、私钥解析、密钥文件对还原

use std::path::PathBuf;

use tauri::State;

use crate::errors::{AppError, AppResult};
use crate::ssh_key::{self, SshKeyInfo};
use crate::vault::VaultState;

/// 读私钥文件为文本（前端选完文件后调用，再交给 parse_ssh_key）
#[tauri::command]
pub fn read_ssh_key_file(path: String) -> AppResult<String> {
    ssh_key::read_key_file(&PathBuf::from(path))
}

/// 解析私钥原文：返回公钥 / 指纹 / 算法与解析状态（需口令、口令错误、格式认不出）
#[tauri::command]
pub fn parse_ssh_key(private_key: String, passphrase: Option<String>) -> SshKeyInfo {
    ssh_key::inspect(&private_key, passphrase.as_deref())
}

/// 密钥文件保存对话框的默认落点：`~/.ssh`（存在时）下的 `file_name`，否则家目录下。
/// 只拼路径不建目录——用户在对话框里确认了才落盘
#[tauri::command]
pub fn default_ssh_path(file_name: String) -> AppResult<String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .ok_or_else(|| AppError::Other("无法确定家目录".into()))?;
    let dir = if home.join(".ssh").is_dir() {
        home.join(".ssh")
    } else {
        home
    };
    Ok(dir.join(file_name).to_string_lossy().into_owned())
}

#[derive(serde::Serialize)]
pub struct SshKeyFiles {
    pub private_path: String,
    pub public_path: String,
}

/// 把私钥 / 公钥还原为密钥文件对（明文落盘，必须先重验主密码）
///
/// `path` 为私钥落点，公钥写到 `path` + `.pub`；`public_key` 为空时后端从私钥派生。
#[tauri::command]
pub fn export_ssh_key(
    path: String,
    private_key: String,
    public_key: String,
    passphrase: Option<String>,
    master_password: String,
    state: State<'_, VaultState>,
) -> AppResult<SshKeyFiles> {
    if !state.verify_master_password(&master_password)? {
        return Err(AppError::InvalidPassword);
    }
    let (p, q) = ssh_key::export_pair(
        &PathBuf::from(path),
        &private_key,
        &public_key,
        passphrase.as_deref(),
    )?;
    Ok(SshKeyFiles {
        private_path: p.to_string_lossy().into_owned(),
        public_path: q.to_string_lossy().into_owned(),
    })
}
