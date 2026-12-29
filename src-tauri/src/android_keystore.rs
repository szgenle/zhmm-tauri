//! Android 签名密钥库（JKS / PKCS#12）解析：校验库口令后列出条目别名并计算证书指纹。
//!
//! 证书本身在密钥库里是明文（库口令保护的是私钥与整体校验），所以只要能打开密钥库
//! 就能算指纹，不需要密钥口令；密钥口令仍只当字段保存，这里不碰私钥、不改写文件。
//! 指纹输出沿用 keytool 的样式（大写十六进制、冒号分隔），方便直接对照 / 粘贴给平台。

use std::io::Cursor;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use md5::Md5;
use sha1::{Digest, Sha1};
use sha2::Sha256;

use crate::errors::{AppError, AppResult};

pub const FORMAT_JKS: &str = "JKS";
pub const FORMAT_PKCS12: &str = "PKCS12";

const KIND_PRIVATE_KEY: &str = "private_key";
const KIND_CERTIFICATE: &str = "certificate";

/// 解析状态：ok 拿到条目 / wrong_password 口令不对 / unrecognized 不是这两种格式或文件损坏
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeystoreStatus {
    Ok,
    WrongPassword,
    Unrecognized,
}

/// 密钥库里的一个条目（只列带证书的；没证书的条目算不出指纹）
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct KeystoreEntryInfo {
    pub alias: String,
    /// private_key（带私钥，Android 签名用这个）/ certificate（仅证书）
    pub kind: &'static str,
    pub sha1: String,
    pub sha256: String,
    pub md5: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct KeystoreInfo {
    pub status: KeystoreStatus,
    /// 识别出的格式（JKS / PKCS12）；unrecognized 时为空串
    pub format: &'static str,
    pub entries: Vec<KeystoreEntryInfo>,
}

/// 入口：文件型字段值里的 base64 密钥库字节 + 库口令。
/// 只有 base64 本身坏了才返回 Err；口令不对 / 格式认不出由 status 区分
pub fn inspect_b64(data_b64: &str, password: &str) -> AppResult<KeystoreInfo> {
    let bytes = B64
        .decode(data_b64.trim())
        .map_err(|_| AppError::Invalid("密钥库数据不是有效的 base64".into()))?;
    Ok(inspect(&bytes, password))
}

pub fn inspect(data: &[u8], password: &str) -> KeystoreInfo {
    match detect(data) {
        Some(FORMAT_JKS) => inspect_jks(data, password),
        Some(FORMAT_PKCS12) => inspect_pkcs12(data, password),
        _ => unrecognized(),
    }
}

/// 按文件头识别格式：JKS 是魔数 0xFEEDFEED，PKCS#12 是 DER 编码（首字节 SEQUENCE 标签 0x30）。
/// 不看扩展名——Android Studio 新建的 `.jks` 很多内部其实是 PKCS#12
fn detect(data: &[u8]) -> Option<&'static str> {
    if data.len() >= 4 && u32::from_be_bytes([data[0], data[1], data[2], data[3]]) == 0xfeedfeed {
        return Some(FORMAT_JKS);
    }
    if data.first() == Some(&0x30) {
        return Some(FORMAT_PKCS12);
    }
    None
}

fn inspect_jks(data: &[u8], password: &str) -> KeystoreInfo {
    let mut ks = jks::KeyStore::new();
    match ks.load(Cursor::new(data), password.as_bytes()) {
        Ok(()) => {
            let mut entries = Vec::new();
            for alias in ks.aliases() {
                if ks.is_private_key_entry(&alias) {
                    if let Ok(entry) = ks.get_raw_private_key_entry(&alias) {
                        // 证书链第一张是实体证书（其余是中间 / 根证书，不参与指纹）
                        if let Some(leaf) = entry.certificate_chain.first() {
                            entries.push(entry_info(alias, KIND_PRIVATE_KEY, &leaf.content));
                        }
                    }
                } else if let Ok(tce) = ks.get_trusted_certificate_entry(&alias) {
                    entries.push(entry_info(
                        alias,
                        KIND_CERTIFICATE,
                        &tce.certificate.content,
                    ));
                }
            }
            ok(FORMAT_JKS, entries)
        }
        // load() 末尾的 digest 校验覆盖口令与整体完整性，口令不对报 InvalidDigest
        Err(jks::KeyStoreError::InvalidDigest) => wrong_password(FORMAT_JKS),
        Err(_) => unrecognized(),
    }
}

fn inspect_pkcs12(data: &[u8], password: &str) -> KeystoreInfo {
    use p12_keystore::KeyStoreEntry as P12Entry;

    match p12_keystore::KeyStore::from_pkcs12(
        data,
        password,
        p12_keystore::Pkcs12ImportPolicy::default(),
    ) {
        Ok(ks) => {
            let mut entries = Vec::new();
            for (alias, entry) in ks.entries() {
                match entry {
                    P12Entry::PrivateKeyChain(chain) => {
                        if let Some(leaf) = chain.certs().first() {
                            entries.push(entry_info(
                                alias.clone(),
                                KIND_PRIVATE_KEY,
                                leaf.as_der(),
                            ));
                        }
                    }
                    P12Entry::Certificate(cert) => {
                        entries.push(entry_info(alias.clone(), KIND_CERTIFICATE, cert.as_der()));
                    }
                    P12Entry::Secret(_) => {}
                }
            }
            ok(FORMAT_PKCS12, entries)
        }
        Err(e) if is_wrong_password(&e) => wrong_password(FORMAT_PKCS12),
        Err(_) => unrecognized(),
    }
}

/// 口令不对在 PKCS#12 里的几种表现：MAC 校验失败 / 解密后 padding 校验失败 / PBES 解开失败
fn is_wrong_password(e: &p12_keystore::error::Error) -> bool {
    use p12_keystore::error::Error as P12Error;
    matches!(
        e,
        P12Error::MacError(_) | P12Error::UnpadError | P12Error::Pkcs5Error(_)
    )
}

fn ok(format: &'static str, mut entries: Vec<KeystoreEntryInfo>) -> KeystoreInfo {
    // 条目顺序要稳定（JKS 的 alias 来自 HashMap，每次不一样）
    entries.sort_by(|a, b| a.alias.cmp(&b.alias));
    KeystoreInfo {
        status: KeystoreStatus::Ok,
        format,
        entries,
    }
}

fn wrong_password(format: &'static str) -> KeystoreInfo {
    KeystoreInfo {
        status: KeystoreStatus::WrongPassword,
        format,
        entries: Vec::new(),
    }
}

fn unrecognized() -> KeystoreInfo {
    KeystoreInfo {
        status: KeystoreStatus::Unrecognized,
        format: "",
        entries: Vec::new(),
    }
}

fn entry_info(alias: String, kind: &'static str, cert_der: &[u8]) -> KeystoreEntryInfo {
    KeystoreEntryInfo {
        alias,
        kind,
        sha1: colon_hex(&Sha1::digest(cert_der)),
        sha256: colon_hex(&Sha256::digest(cert_der)),
        md5: colon_hex(&Md5::digest(cert_der)),
    }
}

/// keytool 风格指纹：大写十六进制、冒号分隔（如 5C:6A:7E:…）
fn colon_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(bytes.len() * 3);
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 {
            out.push(':');
        }
        // 写入 String 不会失败
        let _ = write!(out, "{b:02X}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // 夹具由 JDK 17 keytool 生成（tests/fixtures/android_signing/）：
    //  debug.jks         JKS，storepass = keypass = android，alias androiddebugkey
    //  debug_keypass.jks JKS，storepass = storepass123 但 keypass = keypass123，alias release
    //  upload.p12        PKCS12，storepass = storepass123，alias upload
    // 指纹预期值取自 keytool -list -v（MD5 由 openssl 对导出证书 DER 计算）
    const DEBUG_JKS: &[u8] = include_bytes!("../tests/fixtures/android_signing/debug.jks");
    const KEYPASS_JKS: &[u8] =
        include_bytes!("../tests/fixtures/android_signing/debug_keypass.jks");
    const UPLOAD_P12: &[u8] = include_bytes!("../tests/fixtures/android_signing/upload.p12");

    const DEBUG_SHA1: &str = "5C:6A:7E:B7:DB:01:C9:23:4D:F9:25:51:E8:B5:38:EB:99:B4:D3:9E";
    const DEBUG_SHA256: &str = "8E:F9:48:C9:DF:82:81:11:97:64:FF:09:EB:AD:78:DC:7D:FF:18:56:F2:C8:4F:A3:E9:D3:3F:F0:5E:C0:78:F1";
    const DEBUG_MD5: &str = "DF:0C:AA:D2:B2:7C:9C:C2:36:83:EC:7A:C6:3D:A7:94";

    const RELEASE_SHA1: &str = "EF:4E:3A:3C:80:FD:CC:BC:D9:5F:CD:DE:93:4A:4A:57:35:71:CD:ED";
    const RELEASE_SHA256: &str = "B0:5C:D5:A1:29:66:7C:AE:80:5E:08:5C:DF:64:C4:8A:49:41:77:C2:56:F9:83:77:F1:6D:5B:7E:0D:7A:BC:94";
    const RELEASE_MD5: &str = "A9:03:93:CC:28:CA:BB:DF:66:6A:67:58:D8:7B:22:8E";

    const UPLOAD_SHA1: &str = "80:B7:05:19:69:8A:25:A5:22:3F:5C:59:F0:C6:DF:93:8E:3B:B8:51";
    const UPLOAD_SHA256: &str = "38:76:FF:1C:53:94:DC:E7:DB:7C:D2:B1:20:25:8E:5B:E7:7C:6F:71:2D:FC:7D:55:64:A0:B7:27:9D:17:49:97";
    const UPLOAD_MD5: &str = "E5:F6:E5:B3:44:B3:02:F9:CD:99:9B:9D:4F:3E:05:7B";

    #[test]
    fn jks_fingerprints_match_keytool() {
        let info = inspect(DEBUG_JKS, "android");
        assert_eq!(info.status, KeystoreStatus::Ok);
        assert_eq!(info.format, FORMAT_JKS);
        assert_eq!(info.entries.len(), 1);
        let e = &info.entries[0];
        assert_eq!(e.alias, "androiddebugkey");
        assert_eq!(e.kind, KIND_PRIVATE_KEY);
        assert_eq!(e.sha1, DEBUG_SHA1);
        assert_eq!(e.sha256, DEBUG_SHA256);
        assert_eq!(e.md5, DEBUG_MD5);
    }

    #[test]
    fn jks_key_password_is_not_needed_for_fingerprints() {
        // 库口令对、密钥口令不同：照样能读证书指纹（只校验库口令的 digest）
        let info = inspect(KEYPASS_JKS, "storepass123");
        assert_eq!(info.status, KeystoreStatus::Ok);
        assert_eq!(info.entries.len(), 1);
        let e = &info.entries[0];
        assert_eq!(e.alias, "release");
        assert_eq!(e.sha1, RELEASE_SHA1);
        assert_eq!(e.sha256, RELEASE_SHA256);
        assert_eq!(e.md5, RELEASE_MD5);

        // 拿密钥口令当库口令 → 打不开，按口令不对报
        let info = inspect(KEYPASS_JKS, "keypass123");
        assert_eq!(info.status, KeystoreStatus::WrongPassword);
        assert_eq!(info.format, FORMAT_JKS);
        assert!(info.entries.is_empty());
    }

    #[test]
    fn pkcs12_fingerprints_match_keytool() {
        let info = inspect(UPLOAD_P12, "storepass123");
        assert_eq!(info.status, KeystoreStatus::Ok);
        assert_eq!(info.format, FORMAT_PKCS12);
        assert_eq!(info.entries.len(), 1);
        let e = &info.entries[0];
        assert_eq!(e.alias, "upload");
        assert_eq!(e.kind, KIND_PRIVATE_KEY);
        assert_eq!(e.sha1, UPLOAD_SHA1);
        assert_eq!(e.sha256, UPLOAD_SHA256);
        assert_eq!(e.md5, UPLOAD_MD5);
    }

    #[test]
    fn wrong_password_reports_wrong_password() {
        let info = inspect(DEBUG_JKS, "wrongpass");
        assert_eq!(info.status, KeystoreStatus::WrongPassword);
        assert!(info.entries.is_empty());

        let info = inspect(UPLOAD_P12, "wrongpass");
        assert_eq!(info.status, KeystoreStatus::WrongPassword);
        assert_eq!(info.format, FORMAT_PKCS12);
        assert!(info.entries.is_empty());
    }

    #[test]
    fn unrecognized_inputs() {
        // 空 / 随便的字节 / 看起来像 DER 但内容不是 PKCS#12
        for data in [
            &b""[..],
            &b"not a keystore at all"[..],
            &[0x30, 0x03, 0x02, 0x01, 0x00][..],
            &[0x00, 0x01, 0x02, 0x03][..],
        ] {
            let info = inspect(data, "whatever");
            assert_eq!(info.status, KeystoreStatus::Unrecognized, "data={data:?}");
            assert!(info.entries.is_empty());
        }
    }

    #[test]
    fn inspect_b64_roundtrip_and_invalid() {
        let b64 = B64.encode(DEBUG_JKS);
        let info = inspect_b64(&b64, "android").unwrap();
        assert_eq!(info.status, KeystoreStatus::Ok);
        assert_eq!(info.entries[0].sha1, DEBUG_SHA1);

        // 字段值损坏 / 不是 base64 → 直接报错，不当成 unrecognized
        assert!(inspect_b64("!!!not-base64!!!", "android").is_err());
        // 空串是合法的 base64（解出 0 字节）→ 按格式未识别报
        assert_eq!(
            inspect_b64("", "android").unwrap().status,
            KeystoreStatus::Unrecognized
        );
    }

    #[test]
    fn colon_hex_formats_keytool_style() {
        assert_eq!(colon_hex(&[]), "");
        assert_eq!(colon_hex(&[0x00]), "00");
        assert_eq!(colon_hex(&[0x00, 0x0a, 0xff]), "00:0A:FF");
    }
}
