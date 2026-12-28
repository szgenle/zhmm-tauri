/**
 * 预置数据模组清单
 *
 * 模组 = 可随时装配到账号条目上的"字段包"，与模板共用 TemplateField 字段定义，
 * 同属一套字段类型生态（text/secret/multiline/totp…）。与模板的分工：
 *  - 模板：建条目时的成套业务字段 + 自动匹配推荐（template_id 单选绑定）
 *  - 模组：单个功能块，随时勾选装配/卸载，装配状态不落盘——
 *    从条目数据反推（有数据 = 已装配）
 *
 * 数据落点约定：
 *  - 普通字段（text/secret/multiline…）→ PasswordEntry.custom_fields[key]
 *  - field_type === "totp" → 条目 totp_* 四件套（渲染分发，key 不参与存储）
 *
 * 设计取舍（与 communityTemplates 一致）：alpha 阶段以 TS 常量内置，
 * 后续可平滑切换为远程 JSON 分发。
 */
import type { TemplateField } from "../api";

export interface FieldModule {
  /** 模组 id（会话内标识装配状态，不落盘） */
  id: string;
  /** 模组展示名 */
  name: string;
  /** 单字符 emoji 图标 */
  icon: string;
  /** 一句话介绍（装配弹窗展示） */
  description: string;
  /** 模组包含的字段定义 */
  fields: TemplateField[];
}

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
    id: "pin_code",
    name: "PIN 码",
    icon: "🔢",
    description: "支付 / 设备 / SIM 卡的独立数字口令",
    fields: [
      {
        key: "pin_code",
        label: "PIN 码",
        field_type: "secret",
        placeholder: "通常 4~8 位数字",
      },
    ],
  },
];
