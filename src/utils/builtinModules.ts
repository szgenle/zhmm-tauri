/**
 * 预置数据模组清单
 *
 * 模组 = 可随时装配到账号条目上的"字段包"，与模板共用 TemplateField 字段定义，
 * 同属一套字段类型生态（text/secret/multiline/totp…）。两者在同一个装配弹窗里呈现，分工：
 *  - 模板：成套业务字段 + 自动匹配推荐，单选互斥（落条目 template_id，列表页据此渲染扩展列）
 *  - 模组：单个功能块，多选，随时装配/卸载，装配状态不落盘——
 *    从条目数据反推（有数据 = 已装配）
 *
 * 数据落点约定：
 *  - 普通字段（text/secret/multiline…）→ PasswordEntry.custom_fields[key]
 *  - field_type === "file" → 同样落 custom_fields[key]，但值是 base64 JSON（编码见 utils/fileField.ts）
 *  - field_type === "totp" → 条目 totp_* 四件套（渲染分发，key 不参与存储）
 *
 * 设计取舍（与 communityTemplates 一致）：alpha 阶段以 TS 常量内置，
 * 后续可平滑切换为远程 JSON 分发。
 */
import type { TemplateField } from "../api";

/**
 * 模组分组标记：装配弹窗左栏按它把相邻同组切成一段，段间画分割线；
 * 缺省 = 通用段（无标签，不隔线）。
 */
export type FieldModuleGroup = "general" | "developer";

/** 分组在分割线上的展示名；general 是默认态，不设名 */
export const MODULE_GROUP_LABELS: Partial<Record<FieldModuleGroup, string>> = {
  developer: "开发者",
};

export interface FieldModule {
  /** 模组 id（会话内标识装配状态，不落盘） */
  id: string;
  /** 模组展示名 */
  name: string;
  /** 单字符 emoji 图标 */
  icon: string;
  /** 一句话介绍（装配弹窗展示） */
  description: string;
  /** 归属分组（装配弹窗左栏分段展示用，不落盘）；缺省 = 通用段 */
  group?: FieldModuleGroup;
  /** 模组包含的字段定义 */
  fields: TemplateField[];
}

/**
 * SSH 密钥模组的字段 key 与模组 id。
 * 这个模组带专属动作（从文件读入 / 解析 / 还原密钥文件），SshKeyActions 与编辑对话框靠这些常量对接，
 * 避免魔法字符串散落；改 key 等于改存量数据的落点，不要动。
 */
export const SSH_KEY_MODULE_ID = "ssh_key";
export const SSH_FIELDS = {
  privateKey: "ssh_private_key",
  publicKey: "ssh_public_key",
  passphrase: "ssh_passphrase",
  fingerprint: "ssh_fingerprint",
  algorithm: "ssh_algorithm",
} as const;

/**
 * Android 签名模组的字段 key 与模组 id。
 * AndroidSigningActions（解析 / 新建密钥库）与编辑对话框靠这些常量对接；改 key 等于改存量数据的落点，不要动。
 */
export const ANDROID_SIGNING_MODULE_ID = "android_signing";
export const ANDROID_FIELDS = {
  keystoreFile: "android_keystore_file",
  keystorePassword: "android_keystore_password",
  alias: "android_key_alias",
  keyPassword: "android_key_password",
  sha1: "android_cert_sha1",
  sha256: "android_cert_sha256",
  md5: "android_cert_md5",
} as const;

export const BUILTIN_MODULES: FieldModule[] = [
  {
    id: "totp",
    name: "两步验证 (TOTP)",
    icon: "🔑",
    description: "基于时间的一次性验证码，支持 otpauth 导入与二维码识别",
    fields: [{ key: "totp", label: "两步验证", field_type: "totp" }],
  },
  {
    id: "recovery_codes",
    name: "二步验证恢复码",
    icon: "🆘",
    description: "服务方发放的一次性备用码，验证器丢失时救急登录",
    fields: [
      {
        key: "recovery_codes",
        label: "恢复码",
        field_type: "multiline",
        placeholder: "每行一个；用掉一个删一个",
      },
    ],
  },
  {
    id: "security_questions",
    name: "安全问题",
    icon: "❓",
    description: "密保问答，找回账号时的身份凭证",
    fields: [
      {
        key: "security_questions",
        label: "问答",
        field_type: "multiline",
        placeholder: "格式：问题 —— 答案（每行一条）",
      },
    ],
  },
  {
    // 驾驶证与行驶证是同源证件（车管所），常一起装配在同一条目（如交管12123 账号），
    // 故做成可多选的模组而非单选互斥的类型；字段 key 与历史模板版保持一致，已填数据无缝继承
    id: "driver_license",
    name: "驾驶证",
    icon: "🚗",
    description: "证号 / 准驾车型 / 有效期等，可与行驶证装配在同一个条目",
    fields: [
      {
        key: "license_no",
        label: "证号",
        field_type: "secret",
        placeholder: "与身份证号相同",
      },
      { key: "holder_name", label: "姓名", field_type: "text" },
      {
        key: "drive_class",
        label: "准驾车型",
        field_type: "text",
        placeholder: "C1 / C2 / A2…",
      },
      { key: "first_issue_date", label: "初次领证日期", field_type: "date" },
      { key: "valid_until", label: "有效期至", field_type: "date" },
      { key: "file_no", label: "档案编号", field_type: "text" },
    ],
  },
  {
    id: "vehicle_license",
    name: "行驶证",
    icon: "🚙",
    description: "车牌 / VIN / 发动机号等，一车一本，可与驾驶证装配在同一个条目",
    fields: [
      {
        key: "plate_no",
        label: "车牌号",
        field_type: "text",
        placeholder: "如：粤B·12345",
      },
      {
        key: "vehicle_type",
        label: "车辆类型",
        field_type: "text",
        placeholder: "小型轿车 / SUV / MPV…",
      },
      { key: "owner", label: "所有人", field_type: "text" },
      { key: "model", label: "品牌型号", field_type: "text" },
      {
        key: "vin",
        label: "车辆识别代号",
        field_type: "text",
        placeholder: "VIN，17 位",
      },
      { key: "engine_no", label: "发动机号", field_type: "text" },
      { key: "register_date", label: "注册日期", field_type: "date" },
    ],
  },
  {
    id: SSH_KEY_MODULE_ID,
    name: "SSH 密钥",
    icon: "🗝️",
    group: "developer",
    description: "保存私钥 / 公钥 / 口令，可从密钥文件读入自动解析指纹，也能随时还原成密钥文件",
    fields: [
      {
        key: SSH_FIELDS.privateKey,
        label: "私钥",
        field_type: "multiline_secret",
        placeholder: "-----BEGIN OPENSSH PRIVATE KEY-----",
      },
      {
        key: SSH_FIELDS.publicKey,
        label: "公钥",
        field_type: "multiline",
        placeholder: "ssh-ed25519 AAAA… user@host",
      },
      {
        key: SSH_FIELDS.passphrase,
        label: "口令",
        field_type: "secret",
        placeholder: "私钥口令（无则留空）",
      },
      {
        key: SSH_FIELDS.fingerprint,
        label: "指纹",
        field_type: "text",
        placeholder: "SHA256:…（从文件读入时自动填）",
      },
      {
        key: SSH_FIELDS.algorithm,
        label: "算法",
        field_type: "text",
        placeholder: "ED25519 / RSA 4096（从文件读入时自动填）",
      },
    ],
  },
  {
    // 密钥库是二进制，走文件型字段原样存取；底栏「解析密钥库」用库口令读出别名与证书指纹（JKS / PKCS#12）
    id: ANDROID_SIGNING_MODULE_ID,
    name: "Android 签名",
    icon: "🔐",
    group: "developer",
    description:
      "保存发布签名密钥库（.jks / .keystore / .p12）及库口令、别名、密钥口令，可自动解析证书指纹，也能直接新建密钥库或随时原样还原成文件",
    fields: [
      { key: ANDROID_FIELDS.keystoreFile, label: "密钥库", field_type: "file" },
      {
        key: ANDROID_FIELDS.keystorePassword,
        label: "库口令",
        field_type: "secret",
        placeholder: "storePassword",
      },
      {
        key: ANDROID_FIELDS.alias,
        label: "别名",
        field_type: "text",
        placeholder: "keyAlias（解析 / 新建密钥库时自动填）",
      },
      {
        key: ANDROID_FIELDS.keyPassword,
        label: "密钥口令",
        field_type: "secret",
        placeholder: "keyPassword（没单独设过就同库口令）",
      },
      {
        key: ANDROID_FIELDS.sha1,
        label: "SHA-1",
        field_type: "text",
        placeholder: "证书指纹（Google / 高德等平台要）",
      },
      {
        key: ANDROID_FIELDS.sha256,
        label: "SHA-256",
        field_type: "text",
        placeholder: "证书指纹（Google 地图 / Firebase）",
      },
      {
        key: ANDROID_FIELDS.md5,
        label: "MD5",
        field_type: "text",
        placeholder: "应用签名（微信等国内 SDK 要）",
      },
    ],
  },
];
