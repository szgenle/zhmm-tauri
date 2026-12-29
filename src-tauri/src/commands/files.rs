//! 文件型字段：二进制文件读入（base64）与还原写盘；路径均来自前端系统对话框

use std::path::PathBuf;

use tauri::State;

use crate::errors::{AppError, AppResult};
use crate::filebytes::{self, FileBytes};
use crate::vault::VaultState;

/// 读文件为 base64（前端选完文件后调用，返回体由前端编码为文件型字段的值）；大小上限由 filebytes 把关
#[tauri::command]
pub fn read_file_b64(path: String) -> AppResult<FileBytes> {
    filebytes::read_as_base64(&PathBuf::from(path))
}

/// 把文件型字段的内容写回磁盘（创建 / 覆盖，0600）；明文落盘，先重验主密码
#[tauri::command]
pub fn write_file_b64(
    path: String,
    data: String,
    master_password: String,
    state: State<'_, VaultState>,
) -> AppResult<()> {
    if !state.verify_master_password(&master_password)? {
        return Err(AppError::InvalidPassword);
    }
    filebytes::write_base64(&PathBuf::from(path), &data, true).map(|_| ())
}

/// 保存对话框的默认落点：家目录下的 `file_name`（只拼路径不建目录）
#[tauri::command]
pub fn default_home_path(file_name: String) -> AppResult<String> {
    let path = filebytes::home_dir()?.join(file_name);
    Ok(path.to_string_lossy().into_owned())
}
