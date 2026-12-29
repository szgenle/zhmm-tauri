//! Android 签名密钥库（JKS / PKCS#12）的解析与新建。
//!
//! 解析：校验库口令后列出条目别名并计算证书指纹。证书本身在密钥库里是明文（库口令保护的是私钥与
//! 整体校验），所以只要能打开密钥库就能算指纹，不需要密钥口令；密钥口令仍只当字段保存，这里不碰私钥、
//! 不改写文件。指纹输出沿用 keytool 的样式（大写十六进制、冒号分隔），方便直接对照 / 粘贴给平台。
//!
//! 新建：相当于 keytool -genkeypair 那一串命令——RSA 2048 + SHA256withRSA 自签名证书，打包成 PKCS#12
//! （与 Android Studio 新建向导产出的 .jks 内容一致，算法取 JDK 17 默认的 PBES2 AES-256 + HMAC-SHA256）。

use std::io::Cursor;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chrono::{Datelike, Duration as ChronoDuration, Utc};
use md5::Md5;
use rand::RngCore;
use rsa::pkcs8::EncodePrivateKey;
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

// ===== 新建密钥库 =====

/// 有效期默认值：与 Android 官方文档 / Android Studio 一致的 10000 天（约 27 年；
/// Google Play 要求证书至少到 2033-10-22）
pub const DEFAULT_VALIDITY_DAYS: u32 = 10_000;

const RSA_BITS: usize = 2048;
const ALIAS_MAX: usize = 64;
const PASSWORD_MIN: usize = 6;
const PASSWORD_MAX: usize = 128;
const DN_FIELD_MAX: usize = 64;
const VALIDITY_MAX_DAYS: u32 = 36_500;

/// 新建密钥库的参数（对应 keytool -genkeypair 的那一串选项；证书信息留空就不写进 DN）
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct CreateKeystoreParams {
    pub alias: String,
    /// 库口令；PKCS#12 只有一个口令，密钥口令与它相同
    pub store_password: String,
    pub common_name: String,
    pub organization: String,
    pub organizational_unit: String,
    pub locality: String,
    pub state: String,
    /// 两位国家代码（如 CN）；可留空
    pub country: String,
    /// 有效期（天）；0 → DEFAULT_VALIDITY_DAYS
    pub validity_days: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CreatedKeystore {
    /// PKCS#12 文件字节的 base64，可直接编码进文件型字段
    pub data_b64: String,
    pub size: usize,
    pub validity_days: u32,
    /// 证书到期日（YYYY-MM-DD，UTC）
    pub not_after: String,
    /// 用自家解析器回读的结果，指纹直接拿去填字段
    pub info: KeystoreInfo,
}

/// 新建一个只含单个私钥条目的 PKCS#12 密钥库，并用自家解析器回读自检
pub fn create(params: &CreateKeystoreParams) -> AppResult<CreatedKeystore> {
    let alias = validate_alias(&params.alias)?;
    validate_password(&params.store_password)?;
    let validity_days = match params.validity_days {
        0 => DEFAULT_VALIDITY_DAYS,
        n if n <= VALIDITY_MAX_DAYS => n,
        _ => {
            return Err(AppError::Invalid(format!(
                "有效期最多 {VALIDITY_MAX_DAYS} 天"
            )))
        }
    };

    let (p12, pkcs8_der, not_after) =
        build_pkcs12(alias, &params.store_password, params, validity_days)?;

    // 回读自检：能打开、就一个私钥条目、别名对得上、私钥解出来和生成的一致——有一条不满足就不交付
    let info = inspect(&p12, &params.store_password);
    let reopened = p12_keystore::KeyStore::from_pkcs12(
        &p12,
        &params.store_password,
        p12_keystore::Pkcs12ImportPolicy::default(),
    )
    .ok()
    .and_then(|ks| {
        ks.private_key_chain()
            .map(|(_, chain)| chain.key().as_der().to_vec())
    });
    let self_check = info.status == KeystoreStatus::Ok
        && info.entries.len() == 1
        && info.entries[0].alias == alias
        && reopened.as_deref() == Some(pkcs8_der.as_slice());
    if !self_check {
        return Err(AppError::Crypto("生成的密钥库自检失败".into()));
    }

    Ok(CreatedKeystore {
        data_b64: B64.encode(&p12),
        size: p12.len(),
        validity_days,
        not_after,
        info,
    })
}

fn validate_alias(raw: &str) -> AppResult<&str> {
    let alias = raw.trim();
    if alias.is_empty() {
        return Err(AppError::Invalid("别名不能为空".into()));
    }
    if alias.chars().count() > ALIAS_MAX || alias.chars().any(char::is_control) {
        return Err(AppError::Invalid(format!(
            "别名最多 {ALIAS_MAX} 个字符，且不能含控制字符"
        )));
    }
    Ok(alias)
}

fn validate_password(raw: &str) -> AppResult<()> {
    let n = raw.chars().count();
    if !(PASSWORD_MIN..=PASSWORD_MAX).contains(&n) {
        return Err(AppError::Invalid(format!(
            "口令长度需在 {PASSWORD_MIN}–{PASSWORD_MAX} 位之间"
        )));
    }
    Ok(())
}

/// 返回 (PKCS#12 字节, 私钥 PKCS#8 DER, 到期日)
fn build_pkcs12(
    alias: &str,
    password: &str,
    params: &CreateKeystoreParams,
    validity_days: u32,
) -> AppResult<(Vec<u8>, Vec<u8>, String)> {
    let mut rng = rand::thread_rng();

    // 1. RSA-2048 私钥，导出成 PKCS#8 DER
    let rsa_key = rsa::PrivateKey::new(&mut Rng010(&mut rng), RSA_BITS)
        .map_err(|e| AppError::Crypto(format!("生成 RSA 密钥失败: {e}")))?;
    let pkcs8 = rsa_key
        .to_pkcs8_der()
        .map_err(|e| AppError::Crypto(format!("编码私钥失败: {e}")))?;
    let pkcs8_der = pkcs8.as_bytes().to_vec();

    // 2. 自签名证书，签名算法 SHA256withRSA（keytool 默认）
    let key_pair = rcgen::KeyPair::from_pkcs8_der_and_sign_algo(
        &rustls_pki_types::PrivatePkcs8KeyDer::from(pkcs8.as_bytes()),
        &rcgen::PKCS_RSA_SHA256,
    )
    .map_err(|e| AppError::Crypto(format!("载入私钥失败: {e}")))?;

    let mut cert_params = rcgen::CertificateParams::default();
    let mut dn = rcgen::DistinguishedName::new();
    let now = Utc::now();
    let ends = now + ChronoDuration::days(validity_days as i64);
    cert_params.not_before = rcgen::date_time_ymd(now.year(), now.month() as u8, now.day() as u8);
    cert_params.not_after = rcgen::date_time_ymd(ends.year(), ends.month() as u8, ends.day() as u8);
    // CN 必填，默认用别名；其余字段填了才写
    let cn = if params.common_name.trim().is_empty() {
        alias
    } else {
        dn_field("证书名称 (CN)", &params.common_name)?
    };
    dn.push(rcgen::DnType::CommonName, cn);
    push_dn_opt(
        &mut dn,
        rcgen::DnType::OrganizationName,
        "组织 (O)",
        &params.organization,
    )?;
    push_dn_opt(
        &mut dn,
        rcgen::DnType::OrganizationalUnitName,
        "部门 (OU)",
        &params.organizational_unit,
    )?;
    push_dn_opt(
        &mut dn,
        rcgen::DnType::LocalityName,
        "城市 (L)",
        &params.locality,
    )?;
    push_dn_opt(
        &mut dn,
        rcgen::DnType::StateOrProvinceName,
        "省 / 州 (ST)",
        &params.state,
    )?;
    if !params.country.trim().is_empty() {
        let c = params.country.trim();
        if c.len() != 2 || !c.chars().all(|ch| ch.is_ascii_alphabetic()) {
            return Err(AppError::Invalid("国家代码 (C) 须是两位字母，如 CN".into()));
        }
        dn.push(rcgen::DnType::CountryName, c.to_ascii_uppercase());
    }
    cert_params.distinguished_name = dn;
    let cert = cert_params
        .self_signed(&key_pair)
        .map_err(|e| AppError::Crypto(format!("签发证书失败: {e}")))?;

    // 3. 打包成 PKCS#12。writer 的默认算法就是 JDK 17 的默认值（PBES2 AES-256 + HMAC-SHA256）
    let mut local_key_id = [0u8; 20];
    rng.fill_bytes(&mut local_key_id);
    let key = p12_keystore::PrivateKey::from_der(&pkcs8_der)
        .map_err(|e| AppError::Crypto(format!("封装私钥失败: {e}")))?;
    let cert = p12_keystore::Certificate::from_der(cert.der().as_ref())
        .map_err(|e| AppError::Crypto(format!("封装证书失败: {e}")))?;
    let chain = p12_keystore::PrivateKeyChain::new(local_key_id.to_vec(), key, [cert]);
    let mut ks = p12_keystore::KeyStore::new();
    ks.add_entry(alias, p12_keystore::KeyStoreEntry::PrivateKeyChain(chain));
    let p12 = ks
        .writer(password)
        .write()
        .map_err(|e| AppError::Crypto(format!("写出 PKCS#12 失败: {e}")))?;

    Ok((p12, pkcs8_der, ends.format("%Y-%m-%d").to_string()))
}

/// 项目里的 rand 还是 0.8（rand_core 0.6），而 rsa 0.10 要的是 rand_core 0.10 的 TryCryptoRng，做个转接
struct Rng010<'a, R>(&'a mut R);

impl<R: rand::RngCore + rand::CryptoRng> rsa::rand_core::TryRng for Rng010<'_, R> {
    type Error = std::convert::Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        Ok(self.0.next_u32())
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        Ok(self.0.next_u64())
    }

    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Self::Error> {
        self.0.fill_bytes(dst);
        Ok(())
    }
}

impl<R: rand::RngCore + rand::CryptoRng> rsa::rand_core::TryCryptoRng for Rng010<'_, R> {}

/// 去首尾空白并限长（调用方保证非空）
fn dn_field<'a>(label: &str, raw: &'a str) -> AppResult<&'a str> {
    let v = raw.trim();
    if v.chars().count() > DN_FIELD_MAX {
        return Err(AppError::Invalid(format!(
            "{label}最多 {DN_FIELD_MAX} 个字符"
        )));
    }
    Ok(v)
}

fn push_dn_opt(
    dn: &mut rcgen::DistinguishedName,
    ty: rcgen::DnType,
    label: &str,
    raw: &str,
) -> AppResult<()> {
    if raw.trim().is_empty() {
        return Ok(());
    }
    dn.push(ty, dn_field(label, raw)?);
    Ok(())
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

    // ===== 新建密钥库 =====

    fn sample_params() -> CreateKeystoreParams {
        CreateKeystoreParams {
            alias: "release".into(),
            store_password: "storepass123".into(),
            ..Default::default()
        }
    }

    #[test]
    fn create_produces_pkcs12_that_inspects_back() {
        let created = create(&sample_params()).unwrap();
        assert_eq!(created.validity_days, DEFAULT_VALIDITY_DAYS);
        assert_eq!(created.info.status, KeystoreStatus::Ok);
        assert_eq!(created.info.format, FORMAT_PKCS12);
        // RSA 2048 + 自签证书的 PKCS#12 大约 2.5–3.2 KB
        assert!(
            (2_000..6_000).contains(&created.size),
            "size={}",
            created.size
        );
        assert_eq!(created.info.entries.len(), 1);
        let e = &created.info.entries[0];
        assert_eq!(e.alias, "release");
        assert_eq!(e.kind, KIND_PRIVATE_KEY);
        assert_eq!(e.sha1.len(), 59);
        assert_eq!(e.sha256.len(), 95);
        assert_eq!(e.md5.len(), 47);
        assert_eq!(created.not_after.len(), 10);

        // base64 回解后与解析结果一致；口令不对打不开
        let bytes = B64.decode(&created.data_b64).unwrap();
        assert_eq!(bytes.len(), created.size);
        assert_eq!(inspect(&bytes, "storepass123").entries[0].sha256, e.sha256);
        assert_eq!(
            inspect(&bytes, "wrongpass").status,
            KeystoreStatus::WrongPassword
        );
    }

    #[test]
    fn create_honors_alias_dn_and_validity() {
        let created = create(&CreateKeystoreParams {
            alias: "  upload  ".into(),
            store_password: "storepass123".into(),
            common_name: "My App".into(),
            organization: "Acme".into(),
            country: "cn".into(),
            validity_days: 3650,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(created.info.entries[0].alias, "upload");
        assert_eq!(created.validity_days, 3650);
        let expected = (Utc::now() + ChronoDuration::days(3650))
            .format("%Y-%m-%d")
            .to_string();
        assert_eq!(created.not_after, expected);

        // DN 按填的写：CN / O / C（国家代码转大写），没填的 OU / L / ST 不写
        let bytes = B64.decode(&created.data_b64).unwrap();
        let ks = p12_keystore::KeyStore::from_pkcs12(
            &bytes,
            "storepass123",
            p12_keystore::Pkcs12ImportPolicy::default(),
        )
        .unwrap();
        let (_, chain) = ks.private_key_chain().unwrap();
        let subject = chain.certs()[0].subject();
        assert!(subject.contains("CN=My App"), "{subject}");
        assert!(subject.contains("O=Acme"), "{subject}");
        assert!(subject.contains("C=CN"), "{subject}");
        assert!(!subject.contains("OU="), "{subject}");

        // 默认（CN 留空）用别名当 CN
        let created = create(&sample_params()).unwrap();
        let bytes = B64.decode(&created.data_b64).unwrap();
        let ks = p12_keystore::KeyStore::from_pkcs12(
            &bytes,
            "storepass123",
            p12_keystore::Pkcs12ImportPolicy::default(),
        )
        .unwrap();
        assert_eq!(
            ks.private_key_chain().unwrap().1.certs()[0].subject(),
            "CN=release"
        );
    }

    #[test]
    fn create_rejects_bad_input() {
        let mut p = sample_params();
        p.alias = "   ".into();
        assert!(create(&p).is_err());
        p.alias = "x".repeat(ALIAS_MAX + 1);
        assert!(create(&p).is_err());
        p.alias = "release".into();
        p.store_password = "123".into();
        assert!(create(&p).is_err());
        p.store_password = "storepass123".into();
        p.validity_days = VALIDITY_MAX_DAYS + 1;
        assert!(create(&p).is_err());
        p.validity_days = 0;
        p.country = "China".into();
        assert!(create(&p).is_err());
        p.country = String::new();
        p.organization = "x".repeat(DN_FIELD_MAX + 1);
        assert!(create(&p).is_err());
    }

    /// 本机有 JDK 时用 keytool 交叉验证：能打开、别名对、SHA-1 / SHA-256 与自家解析一致。
    /// 找到的 keytool 全部试一遍（Android Studio 自带的 JBR、系统 JDK 等）。CI 没有 JDK，默认跳过；
    /// `cargo test --lib keytool_reads -- --ignored` 手动跑
    #[test]
    #[ignore = "需要本机 JDK keytool"]
    fn keytool_reads_created_keystore() {
        use std::process::Command;

        let keytools = find_keytools();
        assert!(!keytools.is_empty(), "本机没找到 keytool");
        let created = create(&CreateKeystoreParams {
            alias: "release".into(),
            store_password: "storepass123".into(),
            ..Default::default()
        })
        .unwrap();
        let e = &created.info.entries[0];
        let path = std::env::temp_dir().join(format!("ajot-test-{}.jks", uuid::Uuid::new_v4()));
        std::fs::write(&path, B64.decode(&created.data_b64).unwrap()).unwrap();

        // Android Studio / AGP 常用 .jks 扩展名 + JKS 类型加载（JDK 9+ 的 JKS 实现会按内容探测 PKCS#12），
        // 所以两种 storetype 都要能开；user.language=en 让输出固定成英文好断言
        for keytool in &keytools {
            for store_type in ["PKCS12", "JKS"] {
                let out = Command::new(keytool)
                    .args([
                        "-J-Duser.language=en",
                        "-list",
                        "-v",
                        "-keystore",
                        path.to_str().unwrap(),
                        "-storepass",
                        "storepass123",
                        "-storetype",
                        store_type,
                    ])
                    .output()
                    .expect("keytool 无法启动");
                let stdout = String::from_utf8_lossy(&out.stdout);
                assert!(
                    out.status.success()
                        && stdout.contains("PrivateKeyEntry")
                        && stdout.contains("Alias name: release"),
                    "keytool={} storetype={}\n{}\n{}",
                    keytool.display(),
                    store_type,
                    stdout,
                    String::from_utf8_lossy(&out.stderr)
                );
                assert!(
                    stdout.contains(&e.sha1),
                    "keytool={} 未输出同样的 SHA-1\n{stdout}",
                    keytool.display()
                );
                assert!(
                    stdout.contains(&e.sha256),
                    "keytool={} 未输出同样的 SHA-256\n{stdout}",
                    keytool.display()
                );
            }
        }
        // 设了 AJOT_KEEP_SAMPLE 就把样例留在临时目录（方便拿 jarsigner / apksigner 再验）
        if std::env::var_os("AJOT_KEEP_SAMPLE").is_none() {
            let _ = std::fs::remove_file(&path);
        } else {
            eprintln!("sample keystore: {}", path.display());
        }
    }

    fn find_keytools() -> Vec<std::path::PathBuf> {
        use std::path::PathBuf;
        use std::process::Command;
        let mut candidates = Vec::new();
        if let Some(home) = std::env::var_os("JAVA_HOME") {
            candidates.push(PathBuf::from(home).join("bin/keytool"));
        }
        candidates.push(PathBuf::from(
            "/Applications/Android Studio.app/Contents/jbr/Contents/Home/bin/keytool",
        ));
        if let Ok(home) = Command::new("/usr/libexec/java_home").output() {
            if home.status.success() {
                candidates.push(
                    PathBuf::from(String::from_utf8_lossy(&home.stdout).trim()).join("bin/keytool"),
                );
            }
        }
        candidates.push(PathBuf::from("keytool"));
        let mut found = Vec::new();
        // macOS 上 /usr/bin/keytool 只是没装 Java 时的 stub，跑 -help 会失败，靠这个筛掉
        for c in candidates {
            if found.contains(&c) {
                continue;
            }
            if Command::new(&c)
                .arg("-help")
                .output()
                .is_ok_and(|o| o.status.success())
            {
                found.push(c);
            }
        }
        found
    }
}
