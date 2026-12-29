//! SSH 私钥解析与密钥文件还原。
//!
//! 全程本地完成：不调系统 ssh-keygen、不写临时文件。私钥本身就带着公钥与算法信息，
//! 解析只是把它读出来；还原文件则是反向——把库里存的原文按 ssh 客户端的规矩落盘。
//!
//! 支持的私钥格式：
//! - OpenSSH（`-----BEGIN OPENSSH PRIVATE KEY-----`），含带口令加密的（bcrypt KDF + aes/chacha/3des）
//! - 传统 PEM 里的 RSA 两型（`BEGIN RSA PRIVATE KEY` PKCS#1 / `BEGIN PRIVATE KEY` PKCS#8），仅未加密
//!
//! PuTTY `.ppk`、EC/Ed25519 的 PEM、加密 PEM 不支持：返回 [`SshKeyStatus::Unrecognized`]，
//! 前端只存原文、其余字段手填，不阻塞。

use std::path::{Path, PathBuf};

use ssh_key::{Algorithm, HashAlg, PrivateKey};

use crate::errors::{AppError, AppResult};

/// 解析结论：前端据此决定直接回填 / 索要口令 / 只存原文
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SshKeyStatus {
    /// 解析成功（未加密，或口令解密成功）
    Ok,
    /// 私钥带口令但调用方没给
    NeedPassphrase,
    /// 给了口令但解不开
    WrongPassphrase,
    /// 格式认不出（含不支持的格式）
    Unrecognized,
}

/// 私钥解析结果
#[derive(Debug, Clone, serde::Serialize)]
pub struct SshKeyInfo {
    pub status: SshKeyStatus,
    /// 公钥 authorized_keys 单行（算法 + base64，无注释尾巴）
    pub public_key: String,
    /// SHA256 指纹（`SHA256:` + 无填充 base64）
    pub fingerprint: String,
    /// 算法描述：`ED25519` / `RSA 4096` / `ECDSA nistp256`
    pub algorithm: String,
}

/// 读入私钥文件的大小上限；RSA-16384 的 PEM 也只有十几 KB，再大就不是密钥文件
const MAX_KEY_FILE_BYTES: u64 = 256 * 1024;

/// 读私钥文件为文本（去 BOM、CRLF→LF、trim）；超限或非 UTF-8 报错
pub fn read_key_file(path: &Path) -> AppResult<String> {
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() {
        return Err(AppError::Invalid("不是文件".into()));
    }
    if meta.len() > MAX_KEY_FILE_BYTES {
        return Err(AppError::Invalid("文件过大，不像私钥文件".into()));
    }
    let raw = std::fs::read(path)?;
    let body = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
    let text = String::from_utf8(body.to_vec())
        .map_err(|_| AppError::Invalid("文件不是 UTF-8 文本，无法作为私钥读入".into()))?;
    Ok(normalize(&text))
}

/** 统一换行为 LF 并去首尾空白——OpenSSH 客户端对 CRLF 容错但不保证，入库与落盘一律归一。
 * BOM（Windows 编辑器常见）不属于 Unicode 空白，trim 不会去掉，得单独剥 */
fn normalize(s: &str) -> String {
    s.strip_prefix('\u{FEFF}')
        .unwrap_or(s)
        .replace("\r\n", "\n")
        .trim()
        .to_string()
}

/// 解析私钥；`passphrase` 仅在私钥带口令时使用
pub fn inspect(private_key: &str, passphrase: Option<&str>) -> SshKeyInfo {
    fn info(status: SshKeyStatus, key: Option<&PrivateKey>) -> SshKeyInfo {
        SshKeyInfo {
            status,
            public_key: key
                .and_then(|k| k.public_key().to_openssh().ok())
                .unwrap_or_default(),
            fingerprint: key
                .map(|k| k.fingerprint(HashAlg::Sha256).to_string())
                .unwrap_or_default(),
            algorithm: key.map(describe_algorithm).unwrap_or_default(),
        }
    }

    let text = normalize(private_key);
    let Some(mut key) = load(&text) else {
        return info(SshKeyStatus::Unrecognized, None);
    };
    if key.is_encrypted() {
        let Some(pass) = passphrase.filter(|p| !p.is_empty()) else {
            return info(SshKeyStatus::NeedPassphrase, None);
        };
        match key.decrypt(pass) {
            Ok(k) => key = k,
            Err(_) => return info(SshKeyStatus::WrongPassphrase, None),
        }
    }
    info(SshKeyStatus::Ok, Some(&key))
}

/// 从私钥派生公钥行（解析不出返回 None）；供导出时公钥字段为空的兜底
pub fn derive_public_key(private_key: &str, passphrase: Option<&str>) -> Option<String> {
    let info = inspect(private_key, passphrase);
    (info.status == SshKeyStatus::Ok).then_some(info.public_key)
}

/// 按「OpenSSH → PEM RSA（PKCS#1 → PKCS#8）」顺序尝试解码
fn load(text: &str) -> Option<PrivateKey> {
    if let Ok(k) = PrivateKey::from_openssh(text) {
        return Some(k);
    }
    use rsa::pkcs1::DecodeRsaPrivateKey;
    use rsa::pkcs8::DecodePrivateKey;
    let pem_key = rsa::PrivateKey::from_pkcs1_pem(text)
        .or_else(|_| rsa::PrivateKey::from_pkcs8_pem(text))
        .ok()?;
    let pair = ssh_key::private::RsaKeypair::try_from(&pem_key).ok()?;
    PrivateKey::new(ssh_key::private::KeypairData::Rsa(pair), "").ok()
}

fn describe_algorithm(key: &PrivateKey) -> String {
    match key.algorithm() {
        Algorithm::Ed25519 => "ED25519".into(),
        Algorithm::Rsa { .. } => {
            let bits = match key.public_key().key_data() {
                ssh_key::public::KeyData::Rsa(k) => k.key_size(),
                _ => 0,
            };
            format!("RSA {bits}")
        }
        Algorithm::Ecdsa { curve } => format!("ECDSA {curve}"),
        Algorithm::SkEd25519 => "SK-ED25519（硬件密钥）".into(),
        Algorithm::SkEcdsaSha2NistP256 => "SK-ECDSA（硬件密钥）".into(),
        other => other.to_string(),
    }
}

/// 还原密钥文件对：`private_path` 为私钥落点，公钥写到同路径加 `.pub`。返回两个实际路径。
///
/// - 私钥文件以 0600 创建（unix；ssh 客户端对权限过宽的私钥直接拒用），公钥 0644
/// - 内容统一 LF、末尾补一个换行——部分工具读不了没有尾换行的公钥
/// - `public_key` 为空时从私钥派生；派生失败报错而不是写出一个空 `.pub`
/// - 私钥文件不存在但 `.pub` 已存在 → 拒绝：那个 `.pub` 属于别的私钥，不该被顺手覆盖。
///   私钥已存在则视为整体替换（保存对话框已确认覆盖），两个文件一起写
pub fn export_pair(
    private_path: &Path,
    private_key: &str,
    public_key: &str,
    passphrase: Option<&str>,
) -> AppResult<(PathBuf, PathBuf)> {
    let private_key = normalize(private_key);
    if private_key.is_empty() {
        return Err(AppError::Invalid("私钥为空，无法导出".into()));
    }
    let public_key = normalize(public_key);
    let public_key = if public_key.is_empty() {
        derive_public_key(&private_key, passphrase)
            .ok_or_else(|| AppError::Invalid("公钥为空且无法从私钥派生，请先填写公钥".into()))?
    } else {
        public_key
    };

    let public_path = PathBuf::from(format!("{}.pub", private_path.display()));
    if !private_path.exists() && public_path.exists() {
        return Err(AppError::Invalid(format!(
            "公钥文件已存在：{}；请换一个文件名，或选择覆盖同名私钥",
            public_path.display()
        )));
    }

    write_file(private_path, &format!("{private_key}\n"), true)?;
    write_file(&public_path, &format!("{public_key}\n"), false)?;
    Ok((private_path.to_path_buf(), public_path))
}

/** `secret` 为 true 时文件从一开始就以 0600 创建，避免「先写后改权限」之间有一瞬间是 0644；
 * 公钥文件则绕过 umask 显式设为 0644，与其他 ssh 客户端生成的文件保持一致 */
fn write_file(path: &Path, content: &str, secret: bool) -> AppResult<()> {
    use std::io::Write;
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
    f.write_all(content.as_bytes())?;
    #[cfg(unix)]
    if !secret {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    use ssh_key::rand_core::{TryCryptoRng, TryRng};

    /// 确定性 RNG：ed25519 生成只要 32 字节种子、加密只要盐/IV，随机质量无关紧要
    struct SeqRng(u64);
    impl SeqRng {
        fn step(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            self.0
        }
    }
    impl TryRng for SeqRng {
        type Error = core::convert::Infallible;
        fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
            Ok(self.step() as u32)
        }
        fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
            Ok(self.step())
        }
        fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Self::Error> {
            for b in dst.iter_mut() {
                *b = self.step() as u8;
            }
            Ok(())
        }
    }
    impl TryCryptoRng for SeqRng {}

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zhmm-ssh-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn plaintext_openssh_roundtrip() {
        let key = PrivateKey::random(&mut SeqRng(7), Algorithm::Ed25519).unwrap();
        let text = normalize(&key.to_openssh(ssh_key::LineEnding::LF).unwrap());

        let info = inspect(&text, None);
        assert_eq!(info.status, SshKeyStatus::Ok);
        assert!(info.public_key.starts_with("ssh-ed25519 "));
        assert!(info.fingerprint.starts_with("SHA256:"));
        assert_eq!(info.algorithm, "ED25519");
        // 未加密私钥带不带口令都应解析成功（口令被忽略）
        assert_eq!(inspect(&text, Some("whatever")).status, SshKeyStatus::Ok);
        // CRLF + BOM + 首尾空白都得认
        let messy = format!("\u{FEFF}{}\n\n", text.replace('\n', "\r\n"));
        assert_eq!(inspect(&messy, None).status, SshKeyStatus::Ok);
    }

    #[test]
    fn encrypted_openssh_passphrase_flow() {
        let key = PrivateKey::random(&mut SeqRng(11), Algorithm::Ed25519).unwrap();
        let plain_pub = key.public_key().to_openssh().unwrap();
        let enc = key.encrypt(&mut SeqRng(13), "hunter42").unwrap();
        let text = enc.to_openssh(ssh_key::LineEnding::LF).unwrap().to_string();

        assert_eq!(inspect(&text, None).status, SshKeyStatus::NeedPassphrase);
        assert_eq!(
            inspect(&text, Some("")).status,
            SshKeyStatus::NeedPassphrase
        );
        assert_eq!(
            inspect(&text, Some("nope")).status,
            SshKeyStatus::WrongPassphrase
        );
        let ok = inspect(&text, Some("hunter42"));
        assert_eq!(ok.status, SshKeyStatus::Ok);
        assert_eq!(ok.public_key, plain_pub);
        // 需要口令时不应泄露任何派生字段
        let need = inspect(&text, None);
        assert!(need.public_key.is_empty() && need.fingerprint.is_empty());
    }

    #[test]
    fn unrecognized_inputs() {
        assert_eq!(inspect("hello", None).status, SshKeyStatus::Unrecognized);
        assert_eq!(inspect("", None).status, SshKeyStatus::Unrecognized);
        let fake =
            "-----BEGIN OPENSSH PRIVATE KEY-----\nZ2FyYmFnZQ==\n-----END OPENSSH PRIVATE KEY-----";
        assert_eq!(inspect(fake, None).status, SshKeyStatus::Unrecognized);
    }

    #[test]
    fn pem_rsa_pkcs1_and_pkcs8() {
        let rsa_key = rsa::PrivateKey::new(&mut SeqRng(17), 2048).unwrap();
        use rsa::pkcs1::EncodeRsaPrivateKey;
        use rsa::pkcs8::EncodePrivateKey;

        let pkcs1 = rsa_key.to_pkcs1_pem(rsa::pkcs1::LineEnding::LF).unwrap();
        let info = inspect(&pkcs1, None);
        assert_eq!(info.status, SshKeyStatus::Ok);
        assert_eq!(info.algorithm, "RSA 2048");
        assert!(info.public_key.starts_with("ssh-rsa "));

        let pkcs8 = rsa_key.to_pkcs8_pem(rsa::pkcs8::LineEnding::LF).unwrap();
        let info8 = inspect(&pkcs8, None);
        assert_eq!(info8.status, SshKeyStatus::Ok);
        assert_eq!(info8.public_key, info.public_key);
    }

    #[test]
    fn export_pair_writes_files_with_permissions() {
        let key = PrivateKey::random(&mut SeqRng(23), Algorithm::Ed25519).unwrap();
        let text = normalize(&key.to_openssh(ssh_key::LineEnding::LF).unwrap());
        let expected_pub = key.public_key().to_openssh().unwrap();
        let dir = temp_dir();
        let priv_path = dir.join("id_ed25519");

        // 公钥留空 → 从私钥派生
        let (p, q) = export_pair(&priv_path, &text, "", None).unwrap();
        assert_eq!(p, priv_path);
        assert_eq!(q, dir.join("id_ed25519.pub"));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), format!("{text}\n"));
        assert_eq!(
            std::fs::read_to_string(&q).unwrap(),
            format!("{expected_pub}\n")
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |f: &Path| std::fs::metadata(f).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&p), 0o600);
            assert_eq!(mode(&q), 0o644);
        }
        // 落盘的私钥能原样读回并解析
        let reread = read_key_file(&p).unwrap();
        assert_eq!(inspect(&reread, None).public_key, expected_pub);

        // 私钥已存在 → 整体替换，不报错；CRLF 内容归一为 LF
        let crlf = text.replace('\n', "\r\n");
        export_pair(&priv_path, &crlf, &expected_pub, None).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), format!("{text}\n"));

        // 只有孤儿 .pub 已存在 → 拒绝覆盖
        let other = dir.join("other_key");
        std::fs::write(dir.join("other_key.pub"), "ssh-ed25519 AAAA old\n").unwrap();
        let err = export_pair(&other, &text, "", None).unwrap_err();
        assert!(err.to_string().contains("公钥文件已存在"));

        // 私钥为空 → 报错
        assert!(export_pair(&dir.join("empty"), "", "", None).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_key_file_rejects_oversize_and_non_utf8() {
        let dir = temp_dir();
        let big = dir.join("big");
        std::fs::write(&big, vec![b'a'; MAX_KEY_FILE_BYTES as usize + 1]).unwrap();
        assert!(read_key_file(&big).is_err());
        let bin = dir.join("bin");
        std::fs::write(&bin, [0xFF, 0xFE, 0x00]).unwrap();
        assert!(read_key_file(&bin).is_err());
        assert!(read_key_file(&dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
