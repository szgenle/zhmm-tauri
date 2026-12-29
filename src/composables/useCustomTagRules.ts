/**
 * 自定义标签规则
 *
 * 用户在账号管理左侧标签栏中可创建"自定义标签"，通过一组关键字（OR 语义）
 * 在条目的 url/host 上做不区分大小写的子串匹配，作为虚拟分组使用。
 *
 * 规则不会写入条目的 tags 字段，只是一种动态视图。
 * 持久化到 localStorage：ajot_custom_tag_rules_v1。
 *
 * 预设规则（大厂分组）内置于代码中，关键字只读不可改，
 * 可整体停用/启用（停用 = 不在侧栏显示，规则不删），
 * 停用状态持久化到 localStorage：ajot_preset_tag_rules_disabled_v1。
 */
import { ref } from "vue";

export interface CustomTagRule {
  id: string;
  name: string;
  /** 关键字列表，OR 语义；非空字符串才参与匹配；不区分大小写。 */
  keywords: string[];
}

const STORAGE_KEY = "ajot_custom_tag_rules_v1";

/** 预设停用状态持久化 key（存被停用的预设 id 列表） */
const PRESET_DISABLED_KEY = "ajot_preset_tag_rules_disabled_v1";

/** 用户自定义规则在 selectedTags 数组中的前缀，用于与真实标签区分 */
export const CUSTOM_TAG_PREFIX = "__custom__:";

/** 预设规则在 selectedTags 数组中的前缀 */
export const PRESET_TAG_PREFIX = "__preset__:";

/** 由规则生成在 selectedTags 中使用的 sentinel id */
export function customTagSentinel(rule: CustomTagRule): string {
  return CUSTOM_TAG_PREFIX + rule.id;
}

/** 判断某 sentinel 是否为用户自定义标签 */
export function isCustomTagSentinel(tag: string): boolean {
  return typeof tag === "string" && tag.startsWith(CUSTOM_TAG_PREFIX);
}

/** 由 sentinel 反查 rule.id */
export function ruleIdOfSentinel(tag: string): string {
  return tag.slice(CUSTOM_TAG_PREFIX.length);
}

/** 由预设规则生成 sentinel id */
export function presetTagSentinel(rule: CustomTagRule): string {
  return PRESET_TAG_PREFIX + rule.id;
}

/** 判断某 sentinel 是否为预设标签 */
export function isPresetTagSentinel(tag: string): boolean {
  return typeof tag === "string" && tag.startsWith(PRESET_TAG_PREFIX);
}

/** 由预设 sentinel 反查 rule.id */
export function presetRuleIdOfSentinel(tag: string): string {
  return tag.slice(PRESET_TAG_PREFIX.length);
}

/** 内置大厂预设规则（只读，不持久化） */
export const PRESET_RULES: CustomTagRule[] = [
  {
    id: "preset_tencent",
    name: "腾讯系",
    keywords: ["tencent", "qq.com", "weixin", "wechat", "qcloud", "txcloud", "qlive", "coding.net", "wegame", "dnspod", "douyu", "foxmail"],
  },
  {
    id: "preset_alibaba",
    name: "阿里系",
    keywords: ["alibaba", "aliyun", "taobao", "alipay", "tmall", "dingtalk", "amap", "youku", "qoder.com", "1688", "aliexpress", "ele.me", "fliggy", "lazada", "umeng"],
  },
  {
    id: "preset_bytedance",
    name: "字节系",
    keywords: ["bytedance", "douyin", "toutiao", "oceanengine", "pangle", "feishu", "lark", "csjplatform.com", "trae.ai", "trae.cn", "capcut", "jianying", "xigua"],
  },
  {
    id: "preset_baidu",
    name: "百度系",
    keywords: ["baidu", "bce.baidu", "iqiyi"],
  },
  {
    id: "preset_google",
    name: "Google",
    keywords: ["google", "gmail", "youtube", "gcp", "googleapis", "android.com"],
  },
  {
    id: "preset_microsoft",
    name: "微软",
    keywords: ["microsoft", "azure", "office365", "outlook", "live.com", "xbox", "github.com", "bing", "visualstudio", "linkedin", "nuget"],
  },
  {
    id: "preset_apple",
    name: "苹果",
    keywords: ["apple.com", "icloud", "itunes", "appstore"],
  },
  {
    id: "preset_amazon",
    name: "Amazon",
    keywords: ["amazon", "twitch"],
  },
];

/** 关键字匹配：任一关键字命中 url 即返回 true */
export function matchCustomRule(rule: CustomTagRule, url: string | undefined): boolean {
  if (!rule || !rule.keywords || rule.keywords.length === 0) return false;
  const u = (url || "").trim().toLowerCase();
  if (!u) return false;
  for (const k of rule.keywords) {
    const kw = (k || "").trim().toLowerCase();
    if (kw && u.includes(kw)) return true;
  }
  return false;
}

function loadFromStorage(): CustomTagRule[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const arr = JSON.parse(raw);
    if (!Array.isArray(arr)) return [];
    return arr
      .filter(
        (r: any) =>
          r &&
          typeof r.id === "string" &&
          typeof r.name === "string" &&
          Array.isArray(r.keywords),
      )
      .map((r: any) => ({
        id: r.id,
        name: r.name,
        keywords: r.keywords.filter((x: any) => typeof x === "string"),
      }));
  } catch {
    return [];
  }
}

// 跨组件共享的响应式规则列表
const rules = ref<CustomTagRule[]>(loadFromStorage());

function persist() {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(rules.value));
  } catch {
    /* ignore */
  }
}

function newId(): string {
  return `r${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
}

function loadDisabledPresetIds(): Set<string> {
  try {
    const raw = localStorage.getItem(PRESET_DISABLED_KEY);
    if (!raw) return new Set();
    const arr = JSON.parse(raw);
    if (!Array.isArray(arr)) return new Set();
    return new Set(arr.filter((x: any) => typeof x === "string"));
  } catch {
    return new Set();
  }
}

// 跨组件共享的预设停用 id 集合（停用 = 不在侧栏显示，规则本身不删）
const disabledPresetIds = ref<Set<string>>(loadDisabledPresetIds());

function persistDisabled() {
  try {
    localStorage.setItem(PRESET_DISABLED_KEY, JSON.stringify([...disabledPresetIds.value]));
  } catch {
    /* ignore */
  }
}

/** 预设规则是否启用（未被停用） */
export function isPresetEnabled(id: string): boolean {
  return !disabledPresetIds.value.has(id);
}

/** 启用/停用预设规则；停用仅影响侧栏显隐 */
export function setPresetEnabled(id: string, enabled: boolean) {
  const next = new Set(disabledPresetIds.value);
  if (enabled) next.delete(id);
  else next.add(id);
  disabledPresetIds.value = next;
  persistDisabled();
}

export function useCustomTagRules() {
  function addRule(name: string, keywords: string[]): CustomTagRule {
    const rule: CustomTagRule = {
      id: newId(),
      name: name.trim(),
      keywords: keywords.map((k) => k.trim()).filter(Boolean),
    };
    rules.value = [...rules.value, rule];
    persist();
    return rule;
  }

  function updateRule(id: string, patch: Partial<Omit<CustomTagRule, "id">>) {
    rules.value = rules.value.map((r) => {
      if (r.id !== id) return r;
      return {
        ...r,
        ...(patch.name !== undefined ? { name: patch.name.trim() } : {}),
        ...(patch.keywords !== undefined
          ? { keywords: patch.keywords.map((k) => k.trim()).filter(Boolean) }
          : {}),
      };
    });
    persist();
  }

  function removeRule(id: string) {
    rules.value = rules.value.filter((r) => r.id !== id);
    persist();
  }

  function findRule(id: string): CustomTagRule | undefined {
    return rules.value.find((r) => r.id === id);
  }

  function findPresetRule(id: string): CustomTagRule | undefined {
    return PRESET_RULES.find((r) => r.id === id);
  }

  return {
    rules,
    addRule,
    updateRule,
    removeRule,
    findRule,
    findPresetRule,
    disabledPresetIds,
    isPresetEnabled,
    setPresetEnabled,
  };
}
