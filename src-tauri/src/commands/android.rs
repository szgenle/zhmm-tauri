//! Android 签名密钥库：解析（用库口令打开 JKS / PKCS#12，返回别名与证书指纹）与新建（生成发布签名用密钥库）

use crate::android_keystore::{self, CreateKeystoreParams, CreatedKeystore, KeystoreInfo};
use crate::errors::AppResult;

/// 解析密钥库：`data` 是文件型字段值里的 base64 原文，`password` 为库口令。
/// 口令不对 / 格式认不出不报错，由返回体的 status 区分（见 android_keystore::KeystoreStatus）
#[tauri::command]
pub fn parse_android_keystore(data: String, password: String) -> AppResult<KeystoreInfo> {
    android_keystore::inspect_b64(&data, &password)
}

/// 新建密钥库：RSA 2048 自签名证书打包成 PKCS#12，返回文件字节（base64）与解析好的指纹；
/// 参数不合法（别名空 / 口令太短 / 有效期超限）报 Invalid。生成 RSA 密钥要几十到几百毫秒，
/// 写成 async 让它跑在 Tauri 的线程池上而不是卡主线程
#[tauri::command]
pub async fn create_android_keystore(params: CreateKeystoreParams) -> AppResult<CreatedKeystore> {
    android_keystore::create(&params)
}
