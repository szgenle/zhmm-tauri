<script setup lang="ts">
import { computed, h, nextTick, onMounted, ref } from "vue";
import { NButton, NIcon, NInput, NTag, NSpace, NCheckbox, NPopover, useMessage, useDialog } from "naive-ui";
// NSpace 仍被「标签」列使用；操作列已改为内联布局。
import {
  AddOutline,
  CopyOutline,
  EyeOutline,
  SearchOutline,
  SettingsOutline,
} from "@vicons/ionicons5";
import type { DataTableColumns } from "naive-ui";
import {
  api,
  formatUtime,
  type AccountTemplate,
  type PasswordEntry,
  type PasswordSummary,
} from "../api";
// 内嵌的「模板字段展开行」已移除：异步加载存在「加载中…卡住」与
// 「父行被过滤后展开行残留」等竞态问题；模板字段统一通过双击/编辑
// 对话框查看，避免与 naive-ui DataTable expand 的状态耦合。
import TotpCell from "../components/TotpCell.vue";
import PasswordEditDialog from "../components/PasswordEditDialog.vue";
import PasswordHistoryDialog from "../components/PasswordHistoryDialog.vue";
import TagSidebar, {
  UNCATEGORIZED_TAG,
  isOtherSubSentinel,
  computeVisibleChildrenMap,
  entryMatchesOtherSub,
} from "../components/TagSidebar.vue";
import {
  useCustomTagRules,
  isCustomTagSentinel,
  ruleIdOfSentinel,
  isPresetTagSentinel,
  presetRuleIdOfSentinel,
  matchCustomRule,
  PRESET_RULES,
} from "../composables/useCustomTagRules";
import WelcomeWidget from "../components/WelcomeWidget.vue";
import { usePasswordReveal } from "../composables/usePasswordReveal";
import { openUrl } from "@tauri-apps/plugin-opener";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { copyAndScheduleClear } from "../settings";
import { useRouter } from "vue-router";

const message = useMessage();
const dialog = useDialog();
const router = useRouter();

const searchQuery = ref("");
const selectedRole = ref("");  // 空字符串表示"全部"
const data = ref<PasswordSummary[]>([]);
const loading = ref(false);
const selectedTags = ref<string[]>([]);
const { findRule } = useCustomTagRules();

function findPresetRuleById(id: string) {
  return PRESET_RULES.find((r) => r.id === id);
}

/** 侧栏筛选铅笔：跳到「标签管理」页的筛选板块 */
function goManageFilters() {
  router.push({ name: "tag-dictionary", query: { tab: "filter" } });
}

// 模板查询表：id -> AccountTemplate。仅供「模板」列 chip 渲染使用。
const templateMap = ref<Record<string, AccountTemplate>>({});

/** 从当前数据中提取所有分类，用于下拉选项 */
const roleOptions = computed(() => {
  const roles = new Set<string>();
  for (const entry of data.value) {
    if (entry.role) roles.add(entry.role);
  }
  const opts = [{ label: "全部分类", value: "" }];
  for (const r of roles) {
    opts.push({ label: r, value: r });
  }
  return opts;
});

// 密码明文定时隐藏
const { revealedPasswords, revealPassword } = usePasswordReveal(message);

/**
 * 字符串规范化：去首尾空白 + NFKC + 转小写
 */
function normalize(s: string): string {
  return (s || "").trim().normalize("NFKC").toLowerCase();
}

/** 列表展示用的名称：名称 → 账号 → 网址 → #id */
function displayName(row: PasswordSummary): string {
  if (row.name) return row.name;
  if (row.userID) return row.userID;
  if (row.url) return row.url;
  return `#${row.id}`;
}

const filtered = computed<PasswordSummary[]>(() => {
  let result = data.value;
  // 按分类筛选
  if (selectedRole.value) {
    result = result.filter((row) => row.role === selectedRole.value);
  }
  // 按标签筛选：选中某标签后，所有 tags 包含该标签的记录都显示（含一级和细分位置）
  if (selectedTags.value.length > 0) {
    const wantUncategorized = selectedTags.value.includes(UNCATEGORIZED_TAG);
    const customSelected = selectedTags.value
      .filter((t) => isCustomTagSentinel(t))
      .map((t) => findRule(ruleIdOfSentinel(t)))
      .filter((r): r is NonNullable<typeof r> => !!r);
    const presetSelected = selectedTags.value
      .filter((t) => isPresetTagSentinel(t))
      .map((t) => findPresetRuleById(presetRuleIdOfSentinel(t)))
      .filter((r): r is NonNullable<typeof r> => !!r);
    const otherSubSentinels = selectedTags.value.filter((t) => isOtherSubSentinel(t));
    const primarySet = new Set(primaryTags.value);
    const visibleChildrenMap = otherSubSentinels.length > 0
      ? computeVisibleChildrenMap(data.value, undefined, primarySet)
      : null;
    const realTags = selectedTags.value.filter(
      (t) => t !== UNCATEGORIZED_TAG && !isCustomTagSentinel(t) && !isPresetTagSentinel(t) && !isOtherSubSentinel(t),
    );
    result = result.filter((row) => {
      const tags = (row.tags || []).filter((t) => !!t);
      // 「未分类」语义：
      //  - 用户已配置一级标签时：条目的 tags 不含任何一级标签
      //  - 未配置时（全空）：条目无任何 tag
      const matchUncategorized = wantUncategorized && (
        primarySet.size > 0
          ? !tags.some((t) => primarySet.has(t))
          : tags.length === 0
      );
      const matchReal = realTags.length > 0 && tags.some((t) => realTags.includes(t));
      const matchCustom =
        customSelected.length > 0 &&
        customSelected.some((rule) => matchCustomRule(rule, row.url));
      const matchPreset =
        presetSelected.length > 0 &&
        presetSelected.some((rule) => matchCustomRule(rule, row.url));
      const matchOtherSub =
        otherSubSentinels.length > 0 &&
        visibleChildrenMap !== null &&
        otherSubSentinels.some((s) => entryMatchesOtherSub(row, s, visibleChildrenMap, primarySet));
      return matchUncategorized || matchReal || matchCustom || matchPreset || matchOtherSub;
    });
  }
  // 按搜索关键词筛选
  const q = normalize(searchQuery.value);
  if (!q) return result;
  return result.filter((row) => {
    const fields = [
      row.role, row.name, row.userID, row.phone, row.email, row.url, row.desc,
      ...(row.tags || []),
    ];
    return fields.some((f) => normalize(String(f || "")).includes(q));
  });
});

// 编辑对话框
const showEditDialog = ref(false);
const editEntry = ref<PasswordEntry | null>(null);
const prefillEntry = ref<PasswordEntry | null>(null);

// 历史对话框
const showHistoryDialog = ref(false);
const historyTitle = ref("");
const historyEntryId = ref<number>(0);

// 右键菜单
const showContextMenu = ref(false);
const contextMenuX = ref(0);
const contextMenuY = ref(0);
const contextRow = ref<PasswordSummary | null>(null);

const contextMenuOptions = computed(() => {
  const row = contextRow.value;
  if (!row) return [] as Array<{ label: string; key: string; disabled?: boolean; type?: string }>;
  const opts: Array<{ label?: string; key: string; disabled?: boolean; type?: string }> = [];
  opts.push({ label: "复制账号", key: "copy-user", disabled: !row.userID });
  opts.push({ label: "复制密码", key: "copy" });
  if (row.has_totp) opts.push({ label: "复制动态码", key: "copy-totp" });
  if (row.url) opts.push({ label: "复制网址", key: "copy-url" });
  if (row.url) opts.push({ label: "打开网址", key: "open" });
  opts.push({ key: "d1", type: "divider" });
  opts.push({ label: revealedPasswords.value.has(row.id) ? "隐藏密码" : "显示密码", key: "reveal" });
  opts.push({ label: "编辑", key: "edit" });
  opts.push({ label: "克隆为新记录", key: "clone" });
  opts.push({ label: "历史密码", key: "history" });
  opts.push({ key: "d2", type: "divider" });
  opts.push({ label: "删除", key: "delete" });
  return opts as Array<{ label: string; key: string; disabled?: boolean; type?: string }>;
});

function onRowContextMenu(e: MouseEvent, row: PasswordSummary) {
  e.preventDefault();
  contextRow.value = row;
  showContextMenu.value = false;
  nextTick(() => {
    contextMenuX.value = e.clientX;
    contextMenuY.value = e.clientY;
    showContextMenu.value = true;
  });
}

function handleContextSelect(key: string) {
  showContextMenu.value = false;
  const row = contextRow.value;
  if (!row) return;
  switch (key) {
    case "copy-user": handleCopyUsername(row); break;
    case "copy": handleCopy(row); break;
    case "copy-totp": handleCopyTotp(row); break;
    case "copy-url": handleCopyUrl(row); break;
    case "reveal": revealPassword(row); break;
    case "edit": openEdit(row); break;
    case "clone": handleClone(row); break;
    case "open": handleOpenUrl(row); break;
    case "history": openHistory(row); break;
    case "delete": handleDelete(row); break;
  }
}

function rowProps(row: PasswordSummary) {
  return {
    onContextmenu: (e: MouseEvent) => onRowContextMenu(e, row),
    onDblclick: (e: MouseEvent) => {
      // 避免双击选中文本
      const sel = window.getSelection();
      if (sel) sel.removeAllRanges();
      e.preventDefault();
      openEdit(row);
    },
    style: 'cursor: default; user-select: none;',
  };
}

// --- 操作处理 ---

async function handleCopyUsername(row: PasswordSummary) {
  if (!row.userID) return;
  try {
    await writeText(row.userID);
    message.success("账号已复制到剪贴板");
  } catch (e: any) {
    message.error(`复制失败: ${e}`);
  }
}

async function handleCopyUrl(row: PasswordSummary) {
  if (!row.url) return;
  try {
    await writeText(row.url);
    message.success("网址已复制到剪贴板");
  } catch (e: any) {
    message.error(`复制失败: ${e}`);
  }
}

async function handleCopyTotp(row: PasswordSummary) {
  if (!row.has_totp) return;
  try {
    const code = await api.generateTotp(row.id);
    await copyAndScheduleClear(code.code);
    message.success(`动态码已复制（剩余 ${code.remaining_seconds}s）`);
  } catch (e: any) {
    message.error(`复制失败: ${e}`);
  }
}

async function handleCopy(row: PasswordSummary) {
  try {
    const entry = await api.getPassword(row.id);
    await copyAndScheduleClear(entry.pwd);
    message.success("密码已复制到剪贴板");
  } catch (e: any) {
    message.error(`复制失败: ${e}`);
  }
}

async function handleOpenUrl(row: PasswordSummary) {
  if (!row.url) return;
  try {
    const raw = row.url.trim();
    // opener 插件默认仅允许 http(s)/mailto/tel 等带协议的 URL，这里为缺少协议的网址自动补上 https://
    const normalized = /^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(raw) ? raw : `https://${raw}`;
    await openUrl(normalized);
  } catch (e: any) {
    message.error(`打开失败: ${e}`);
  }
}

function handleDelete(row: PasswordSummary) {
  dialog.warning({
    title: "确认删除",
    content: `确定要删除"${displayName(row)}"吗？此操作不可恢复。`,
    positiveText: "删除",
    negativeText: "取消",
    onPositiveClick: async () => {
      try {
        await api.deletePassword(row.id);
        message.success("已删除");
        loadData();
      } catch (e: any) {
        message.error(`删除失败: ${e}`);
      }
    },
  });
}

function openAdd() {
  editEntry.value = null;
  prefillEntry.value = null;
  showEditDialog.value = true;
}

async function openEdit(row: PasswordSummary) {
  try {
    editEntry.value = await api.getPassword(row.id);
    prefillEntry.value = null;
    showEditDialog.value = true;
  } catch (e: any) {
    message.error(`加载失败: ${e}`);
  }
}

async function handleClone(row: PasswordSummary) {
  try {
    const src = await api.getPassword(row.id);
    // 克隆场景：作为新增打开（editEntry=null），同时预填各字段供修改
    editEntry.value = null;
    prefillEntry.value = src;
    showEditDialog.value = true;
  } catch (e: any) {
    message.error(`加载失败: ${e}`);
  }
}

function openHistory(row: PasswordSummary) {
  historyTitle.value = displayName(row);
  historyEntryId.value = row.id;
  showHistoryDialog.value = true;
}

async function loadData() {
  loading.value = true;
  try {
    const [list, primary] = await Promise.all([
      api.listPasswords(),
      api.getUserPrimaryTags().catch(() => [] as string[]),
    ]);
    data.value = list;
    primaryTags.value = primary;
  } catch (e: any) {
    message.error(`加载失败: ${e}`);
  } finally {
    loading.value = false;
  }
}

/** 用户在「标签词典」勾选的一级标签集合 */
const primaryTags = ref<string[]>([]);

async function loadTemplates() {
  try {
    const list: AccountTemplate[] = await api.listTemplates();
    const m: Record<string, AccountTemplate> = {};
    for (const t of list) m[t.id] = t;
    templateMap.value = m;
  } catch {
    // 静默失败：老库或未解锁场景允许为空
  }
}

// --- 列可见性配置 ---

interface ColumnConfig {
  key: string;
  label: string;
  fixed?: boolean; // fixed 的列不允许隐藏
}

const allColumnConfigs: ColumnConfig[] = [
  { key: "role", label: "分类" },
  { key: "name", label: "名称" },
  { key: "userID", label: "账号", fixed: true },
  { key: "url", label: "网址" },
  { key: "email", label: "邮箱" },
  { key: "phone", label: "手机" },
  { key: "tags", label: "标签" },
  { key: "template", label: "模板" },
  { key: "desc", label: "备注" },
  { key: "totp", label: "2FA" },
  { key: "pwd_utime", label: "密码更新时间" },
  // 密码列默认可见，但允许用户隐藏（公共环境场景）
  { key: "actions", label: "密码" },
];

// v6 起新增 "name" 列，默认可见。仅在未设过 v6 时从 v5/v4 迁移作为全局默认
// v2.0 起前缀由 zhmm_ 切换到 ajot_，迁移由 storageMigration.ts 在启动时统一处理
const STORAGE_KEY = "ajot_visible_columns_v6";
const LEGACY_KEY_V5 = "ajot_visible_columns_v5";
const LEGACY_KEY_V4 = "ajot_visible_columns_v4";
const DEFAULT_TAG_KEY = "__default__";

// 默认勾选：分类、名称、账号(fixed)、网址、邮箱、手机、备注、操作(fixed)
// 标签、 2FA 和密码更新时间 默认隐藏
const DEFAULT_VISIBLE_KEYS = [
  "role", "name", "userID", "url", "email", "phone", "desc", "actions",
];

function loadColumnPrefs(): Record<string, string[]> {
  try {
    const stored = localStorage.getItem(STORAGE_KEY);
    if (stored) {
      const obj = JSON.parse(stored);
      if (obj && typeof obj === "object" && !Array.isArray(obj)) return obj;
    }
  } catch {}
  // 迁移：从 v5 拷贝各标签配置，并为所有配置补上 "name" 列（加在 role 后面）
  try {
    const v5 = localStorage.getItem(LEGACY_KEY_V5);
    if (v5) {
      const obj = JSON.parse(v5);
      if (obj && typeof obj === "object" && !Array.isArray(obj)) {
        const migrated: Record<string, string[]> = {};
        for (const [k, arr] of Object.entries(obj)) {
          if (Array.isArray(arr)) {
            const list = (arr as unknown[]).filter((x): x is string => typeof x === "string");
            if (!list.includes("name")) {
              const idx = list.indexOf("role");
              if (idx >= 0) list.splice(idx + 1, 0, "name");
              else list.unshift("name");
            }
            migrated[k] = list;
          }
        }
        return migrated;
      }
    }
  } catch {}
  // 迁移：把旧 v4 数组作为全局默认
  try {
    const legacy = localStorage.getItem(LEGACY_KEY_V4);
    if (legacy) {
      const arr = JSON.parse(legacy);
      if (Array.isArray(arr) && arr.length > 0) {
        const list = arr.filter((x: unknown): x is string => typeof x === "string");
        if (!list.includes("name")) {
          const idx = list.indexOf("role");
          if (idx >= 0) list.splice(idx + 1, 0, "name");
          else list.unshift("name");
        }
        return { [DEFAULT_TAG_KEY]: list };
      }
    }
  } catch {}
  return {};
}

const columnPrefs = ref<Record<string, string[]>>(loadColumnPrefs());

// 当前作用的存储 key：仅单选一个标签时使用该标签名，否则用全局默认
const currentColumnKey = computed(() =>
  selectedTags.value.length === 1 ? selectedTags.value[0] : DEFAULT_TAG_KEY
);

const visibleColumnKeys = computed<string[]>(() => {
  const key = currentColumnKey.value;
  const own = columnPrefs.value[key];
  if (own && own.length > 0) return own;
  // 单标签无独立配置时，回退到全局默认
  const fallback = columnPrefs.value[DEFAULT_TAG_KEY];
  if (fallback && fallback.length > 0) return fallback;
  return [...DEFAULT_VISIBLE_KEYS];
});

function toggleColumn(key: string) {
  const cfg = allColumnConfigs.find((c) => c.key === key);
  if (cfg?.fixed) return;
  const tagKey = currentColumnKey.value;
  const cur = [...visibleColumnKeys.value];
  const idx = cur.indexOf(key);
  if (idx >= 0) cur.splice(idx, 1);
  else cur.push(key);
  columnPrefs.value = { ...columnPrefs.value, [tagKey]: cur };
  localStorage.setItem(STORAGE_KEY, JSON.stringify(columnPrefs.value));
}

// --- 表格列定义 ---

const allColumns: DataTableColumns<PasswordSummary> = [
  { title: "分类", key: "role", width: 80, ellipsis: { tooltip: true } },
  {
    title: "名称",
    key: "name",
    width: 160,
    ellipsis: { tooltip: true },
  },
  {
    title: "账号",
    key: "userID",
    width: 200,
    render(row) {
      // 账号列只显示 userID；名称、网址由独立列呈现。
      // 若 userID 为空且名称列被隐藏，退一步用 displayName 避免表格出现空行
      const text = row.userID || (visibleColumnKeys.value.includes("name") ? "" : displayName(row));
      const nameNode = text
        ? h(
            'span',
            {
              class: 'username-copy',
              title: '点击复制账号',
              onClick: (e: MouseEvent) => {
                e.stopPropagation();
                handleCopyUsername(row);
              },
            },
            [
              h('span', { class: 'username-text' }, text),
              h(NIcon, { size: 14, class: 'username-copy-icon' }, { default: () => h(CopyOutline) }),
            ]
          )
        : h('span', {}, '');
      // 密码明文已在「密码」列展示，账号列不再重复渲染 reveal 后的明文
      if (!row.has_totp) return nameNode;
      return h('div', {}, [
        nameNode,
        h('div', { style: 'margin-top: 2px' }, [h(TotpCell, { id: row.id })]),
      ]);
    },
  },
  {
    title: "标签",
    key: "tags",
    render(row) {
      if (!row.tags?.length) return "";
      return h(
        NSpace,
        { size: 4 },
        {
          default: () =>
            row.tags.map((t) =>
              h(NTag, { size: "small", round: true }, { default: () => t })
            ),
        }
      );
    },
  },
  {
    title: "模板",
    key: "template",
    width: 130,
    render(row) {
      const id = row.template_id;
      if (!id) return "";
      const tpl = templateMap.value[id];
      const label = tpl ? `${tpl.icon ? tpl.icon + ' ' : ''}${tpl.name}` : id;
      const dangling = !tpl;
      return h(
        NTag,
        {
          size: "small",
          round: true,
          type: dangling ? "warning" : "default",
          title: dangling ? `未知模板 id：${id}` : `模板 id：${id}`,
        },
        { default: () => label },
      );
    },
  },
  {
    title: "网址",
    key: "url",
    width: 200,
    ellipsis: { tooltip: true },
    render(row) {
      if (!row.url) return "";
      return h(
        'span',
        {
          style: 'cursor: pointer; color: var(--n-color-primary, #18a058);',
          title: '点击打开',
          onClick: (e: MouseEvent) => {
            e.stopPropagation();
            handleOpenUrl(row);
          },
        },
        row.url
      );
    },
  },
  {
    title: "邮箱",
    key: "email",
    width: 180,
    ellipsis: { tooltip: true },
  },
  {
    title: "手机",
    key: "phone",
    width: 130,
    ellipsis: { tooltip: true },
  },
  {
    title: "备注",
    key: "desc",
    ellipsis: { tooltip: true },
  },
  {
    title: "2FA",
    key: "totp",
    width: 120,
    render(row) {
      if (!row.has_totp) return "";
      return h(TotpCell, { id: row.id });
    },
  },
  {
    title: "密码更新时间",
    key: "pwd_utime",
    width: 170,
    render: (row) => formatUtime(row.pwd_utime),
  },
  {
    title: "密码",
    key: "actions",
    width: 170,
    render(row) {
      const revealed = revealedPasswords.value.get(row.id);
      const display = revealed || "••••••••";
      return h('div', { class: 'pwd-cell' }, [
        h(
          'span',
          {
            class: 'pwd-text',
            title: '点击复制密码',
            onClick: (e: MouseEvent) => {
              e.stopPropagation();
              handleCopy(row);
            },
          },
          display,
        ),
        h(
          NButton,
          {
            size: 'small',
            quaternary: true,
            circle: true,
            class: 'pwd-eye',
            type: revealed ? 'warning' : 'default',
            title: revealed ? '隐藏密码' : '显示密码',
            onClick: (e: MouseEvent) => {
              e.stopPropagation();
              revealPassword(row);
            },
          },
          { icon: () => h(NIcon, null, { default: () => h(EyeOutline) }) },
        ),
      ]);
    },
  },
];

/**
 * 估算字符串在表格中渲染的像素宽度。
 * - CJK / 全角字符按 14px 计
 * - 其他（ASCII 等）按 7.5px 计
 */
function estimateTextWidth(text: string): number {
  let w = 0;
  for (const ch of text || "") {
    if (/[\u4e00-\u9fff\u3000-\u303f\uff00-\uffef\u3400-\u4dbf]/.test(ch)) {
      w += 14;
    } else {
      w += 7.5;
    }
  }
  return w;
}

// 分类列宽度：取「4 个汉字」与「数据中最长分类名」的较大值，
// 再加上单元格内边距与表头排序图标的固定开销。
const roleColumnWidth = computed(() => {
  const minByCJK = 4 * 14; // 4 个汉字
  let dataMax = 0;
  for (const row of data.value) {
    const w = estimateTextWidth(row.role || "");
    if (w > dataMax) dataMax = w;
  }
  const padding = 44; // 单元格 padding(24) + 表头排序/留白(约 20)
  return Math.ceil(Math.max(minByCJK, dataMax) + padding);
});

const columns = computed<DataTableColumns<PasswordSummary>>(() => {
  const roleW = roleColumnWidth.value;
  // 按用户偏好过滤列；分类列动态宽度
  return allColumns
    .filter((col: any) => visibleColumnKeys.value.includes(col.key))
    .map((col: any) => (col.key === "role" ? { ...col, width: roleW } : col));
});

const searchInputRef = ref<InstanceType<typeof NInput> | null>(null);

onMounted(async () => {
  await Promise.all([loadData(), loadTemplates()]);
  nextTick(() => {
    searchInputRef.value?.focus();
  });
});
</script>

<template>
  <div class="pwd-page">
    <TagSidebar :entries="data" :selected-tags="selectedTags" :primary-tags="primaryTags" @update:selected-tags="v => selectedTags = v" @manage-filters="goManageFilters" />
    <div class="pwd-main">
    <div class="toolbar">
      <div class="toolbar-left">
        <n-select
          v-model:value="selectedRole"
          :options="roleOptions"
          style="width: 130px"
        />
        <n-input
          ref="searchInputRef"
          v-model:value="searchQuery"
          placeholder="搜索账号..."
          clearable
          style="width: 260px"
        >
          <template #prefix>
            <n-icon :size="16" style="opacity: 0.5"><SearchOutline /></n-icon>
          </template>
        </n-input>
      </div>
      <div class="toolbar-right">
        <n-popover trigger="click" placement="bottom-end">
          <template #trigger>
            <n-button quaternary circle>
              <template #icon>
                <n-icon><SettingsOutline /></n-icon>
              </template>
            </n-button>
          </template>
          <div style="min-width: 160px">
            <div style="font-size: 12px; color: var(--n-text-color-3); padding: 0 0 6px; border-bottom: 1px solid var(--n-border-color); margin-bottom: 6px;">
              {{ currentColumnKey === DEFAULT_TAG_KEY ? '全局默认' : `标签：${currentColumnKey}` }}
            </div>
            <div v-for="cfg in allColumnConfigs" :key="cfg.key" style="padding: 4px 0">
              <n-checkbox
                :checked="visibleColumnKeys.includes(cfg.key)"
                :disabled="cfg.fixed"
                @update:checked="toggleColumn(cfg.key)"
              >
                {{ cfg.label }}
              </n-checkbox>
            </div>
          </div>
        </n-popover>
        <n-button type="primary" @click="openAdd">
          <template #icon>
            <n-icon><AddOutline /></n-icon>
          </template>
          添加
        </n-button>
      </div>
    </div>

    <!-- 空库欢迎页 -->
    <WelcomeWidget
      v-if="!loading && data.length === 0 && !searchQuery.trim() && selectedTags.length === 0 && !selectedRole"
      @add="openAdd"
    />
    <n-data-table
      v-else
      class="pwd-table"
      :columns="columns"
      :data="filtered"
      :loading="loading"
      :bordered="false"
      :pagination="{ pageSize: 20 }"
      :row-props="rowProps"
      :flex-height="true"
    />

    <!-- 右键上下文菜单 -->
    <n-dropdown
      placement="bottom-start"
      trigger="manual"
      :show="showContextMenu"
      :options="contextMenuOptions"
      :x="contextMenuX"
      :y="contextMenuY"
      @clickoutside="showContextMenu = false"
      @select="handleContextSelect"
    />

    <!-- 新增/编辑对话框 -->
    <PasswordEditDialog
      :show="showEditDialog"
      :edit-entry="editEntry"
      :prefill-entry="prefillEntry"
      @update:show="showEditDialog = $event"
      @saved="loadData"
    />

    <!-- 历史密码对话框 -->
    <PasswordHistoryDialog
      :show="showHistoryDialog"
      :title="historyTitle"
      :entry-id="historyEntryId"
      @update:show="showHistoryDialog = $event"
      @rolled-back="loadData"
    />
    </div>
  </div>
</template>

<style scoped>
.pwd-page {
  display: flex;
  height: 100%;
  overflow: hidden;
  gap: 0;
}
.pwd-main {
  flex: 1;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  padding: 0;
  min-height: 0;
}
.toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 16px;
  padding: 10px 14px;
  background: var(--app-card-bg);
  border: 1px solid var(--app-border-color);
  border-radius: 10px;
  box-shadow: var(--app-shadow-sm);
  backdrop-filter: blur(8px);
  gap: 12px;
  flex-shrink: 0;
}
.pwd-table {
  flex: 1 1 auto;
  min-height: 0;
}
.toolbar-left {
  display: flex;
  align-items: center;
  gap: 10px;
}
.toolbar-right {
  display: flex;
  align-items: center;
  gap: 8px;
}
/* 用户名单击复制 */
.username-copy {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  cursor: pointer;
  padding: 2px 6px;
  margin: -2px -6px;
  border-radius: 4px;
  transition: background-color 0.15s;
  max-width: 100%;
}
.username-copy:hover {
  background-color: var(--n-action-color, rgba(0, 0, 0, 0.05));
}
.username-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.username-copy-icon {
  opacity: 0;
  flex-shrink: 0;
  color: var(--n-text-color-3, #999);
  transition: opacity 0.15s;
}
.username-copy:hover .username-copy-icon {
  opacity: 1;
}
/* 密码列：左侧明文/星号 + 右侧眼睛切换 */
.pwd-cell {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  max-width: 100%;
}
.pwd-text {
  flex: 1 1 auto;
  min-width: 0;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 13px;
  letter-spacing: 1px;
  cursor: pointer;
  padding: 2px 6px;
  border-radius: 4px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  transition: background-color 0.15s;
}
.pwd-text:hover {
  background-color: var(--n-action-color, rgba(0, 0, 0, 0.05));
}
.pwd-eye {
  flex-shrink: 0;
}
/* 行展开样式已随内嵌展开能力一同移除。 */
</style>
