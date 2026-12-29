//! Android 签名密钥库解析：用库口令打开 JKS / PKCS#12，返回别名与证书指纹

use crate::android_keystore::{self, KeystoreInfo};
use crate::errors::AppResult;

/// 解析密钥库：`data` 是文件型字段值里的 base64 原文，`password` 为库口令。
/// 口令不对 / 格式认不出不报错，由返回体的 status 区分（见 android_keystore::KeystoreStatus）
#[tauri::command]
pub fn parse_android_keystore(data: String, password: String) -> AppResult<KeystoreInfo> {
    android_keystore::inspect_b64(&data, &password)
}
