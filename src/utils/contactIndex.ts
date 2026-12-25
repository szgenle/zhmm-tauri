/**
 * 联系方式索引：把账号按手机号 / 邮箱归堆。
 *
 * 「联系方式浏览」视图的纯数据层，不依赖 Vue。
 * 归一化只用于聚合 key，展示始终取用户原始写法。
 * 账号本身就是已有手机号/邮箱的未绑定条目按隐式绑定并入对应节点。
 */
import type { PasswordSummary } from "../api";

export type ContactKind = "phone" | "email";

/** 大陆手机号：允许号段间夹空格/横线，可带 +86 / 0086 / 86 前缀 */
const PHONE_TOKEN_RE = /(?:\+?86[\s-]?)?1[3-9]\d(?:[\s-]?\d){8}/g;
const EMAIL_TOKEN_RE = /[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/g;
/** 整串邮箱：判断「账号本身是不是邮箱」用，不允许夹杂质 */
const EMAIL_WHOLE_RE = /^[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}$/;

const UNTAGGED_ROLE_LABEL = "未分类";

export interface RoleBucket {
  /** 原始 role，空串表示未填分类 */
  role: string;
  label: string;
  entries: PasswordSummary[];
}

export interface ContactNode {
  /** 归一化后的聚合 key */
  key: string;
  /** 展示值：所有写法里最短的原始写法（最短通常最规范） */
  display: string;
  /** 同一 key 下的其余原始写法 */
  variants: string[];
  entries: PasswordSummary[];
  /** 按 role 分组；length === 1 时视图层隐藏这一层 */
  roles: RoleBucket[];
}

export interface ContactIndex {
  phones: ContactNode[];
  emails: ContactNode[];
  /** 既没绑定手机号/邮箱、账号本身也不是已有联系方式的账号 */
  unbound: PasswordSummary[];
}

/** 归一化手机号：去分隔符；仅当剩余部分是 1 开头的 11 位号码时剥离国家码前缀 */
export function normalizePhone(raw: string): string {
  const s = raw.replace(/[\s\-().（）]/g, "");
  return s.replace(/^(?:\+|00)?86(?=1[3-9]\d{9}$)/, "");
}

/** 归一化邮箱：去首尾空白并转小写（主流邮箱服务商本地部分均不区分大小写） */
export function normalizeEmail(raw: string): string {
  return raw.trim().toLowerCase();
}

/** 账号整串即大陆手机号（可带国家码/分隔符）时返回归一化 key，否则 undefined */
function accountPhoneKey(account: string): string | undefined {
  const norm = normalizePhone(account);
  return /^1[3-9]\d{9}$/.test(norm) ? norm : undefined;
}

/** 账号整串即邮箱时返回归一化 key，否则 undefined */
function accountEmailKey(account: string): string | undefined {
  const s = account.trim();
  return EMAIL_WHOLE_RE.test(s) ? normalizeEmail(s) : undefined;
}

function dedupe(list: string[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const v of list) {
    if (!seen.has(v)) {
      seen.add(v);
      out.push(v);
    }
  }
  return out;
}

/** 从自由文本中提取手机号；一个都提取不到时整串视为一个值，避免丢数据 */
export function extractPhones(raw: string): string[] {
  const s = raw.trim();
  if (!s) return [];
  const hits = s.match(PHONE_TOKEN_RE);
  if (!hits?.length) return [s];
  return dedupe(hits.map((h) => h.trim()));
}

/** 从自由文本中提取邮箱；一个都提取不到时整串视为一个值 */
export function extractEmails(raw: string): string[] {
  const s = raw.trim();
  if (!s) return [];
  const hits = s.match(EMAIL_TOKEN_RE);
  if (!hits?.length) return [s];
  return dedupe(hits);
}

/** 按 role 分桶；未填分类的排最后 */
function buildRoleBuckets(entries: PasswordSummary[]): RoleBucket[] {
  const map = new Map<string, PasswordSummary[]>();
  for (const e of entries) {
    const role = (e.role || "").trim();
    const list = map.get(role);
    if (list) list.push(e);
    else map.set(role, [e]);
  }
  return [...map.entries()]
    .sort(([a], [b]) => {
      if (!a) return 1;
      if (!b) return -1;
      return a.localeCompare(b);
    })
    .map(([role, list]) => ({
      role,
      label: role || UNTAGGED_ROLE_LABEL,
      entries: list,
    }));
}

function buildNodes(
  entries: PasswordSummary[],
  kind: ContactKind
): ContactNode[] {
  const map = new Map<
    string,
    { variants: Set<string>; entries: PasswordSummary[] }
  >();
  for (const e of entries) {
    const raw = kind === "phone" ? e.phone : e.email;
    const tokens = kind === "phone" ? extractPhones(raw) : extractEmails(raw);
    // 同一账号可能写出多个等值写法（大小写/前缀不同）：只挂载一次，但写法都记入 variants
    const seen = new Set<string>();
    for (const token of tokens) {
      const key =
        kind === "phone" ? normalizePhone(token) : normalizeEmail(token);
      if (!key) continue;
      const exist = map.get(key);
      if (exist) {
        exist.variants.add(token);
        if (!seen.has(key)) exist.entries.push(e);
      } else {
        map.set(key, { variants: new Set([token]), entries: [e] });
      }
      seen.add(key);
    }
  }
  return [...map.entries()]
    .map(([key, { variants, entries: list }]) => {
      const sorted = [...variants].sort(
        (a, b) => a.length - b.length || (a < b ? -1 : a > b ? 1 : 0)
      );
      return {
        key,
        display: sorted[0],
        variants: sorted.slice(1),
        entries: list,
        roles: buildRoleBuckets(list),
      } satisfies ContactNode;
    })
    .sort((a, b) => a.display.localeCompare(b.display));
}

export function buildContactIndex(entries: PasswordSummary[]): ContactIndex {
  const phones = buildNodes(entries, "phone");
  const emails = buildNodes(entries, "email");

  // 「未绑定」的条目里，账号本身就是已有手机号/邮箱的按隐式绑定处理：
  // 并入对应联系方式节点，不再留在「未绑定联系方式」中；
  // 账号对应的联系方式不存在时保持未绑定（不凭账号新建节点）
  const phoneNodes = new Map(phones.map((n) => [n.key, n] as const));
  const emailNodes = new Map(emails.map((n) => [n.key, n] as const));
  const touched = new Set<ContactNode>();
  const unbound: PasswordSummary[] = [];

  for (const e of entries) {
    if (extractPhones(e.phone).length || extractEmails(e.email).length) continue;
    const phoneKey = accountPhoneKey(e.userID);
    let node: ContactNode | undefined;
    if (phoneKey !== undefined) node = phoneNodes.get(phoneKey);
    if (node === undefined) {
      const emailKey = accountEmailKey(e.userID);
      if (emailKey !== undefined) node = emailNodes.get(emailKey);
    }
    if (node === undefined) {
      unbound.push(e);
    } else {
      node.entries.push(e);
      touched.add(node);
    }
  }
  // 并入后 role 分桶需要重算
  for (const n of touched) n.roles = buildRoleBuckets(n.entries);

  return { phones, emails, unbound };
}
