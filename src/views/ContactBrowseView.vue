<script setup lang="ts">
/**
 * 联系方式浏览视图
 *
 * 以手机号 / 邮箱为索引查看关联账号：
 * - 顶层分「手机」「邮箱」两类，各自列出号码节点
 * - 号码下按 role（身份）分组；该号码只涉及一个 role 时隐藏这一层
 * - 既无手机也无邮箱的账号归入「未绑定」；账号本身就是已有手机号/邮箱的除外，并入对应节点
 * - 聚合 key 经过归一化（大小写、分隔符、国家码前缀），展示始终用原始写法
 * - 同一账号可同时出现在多个节点下，这是索引视图的固有属性
 */
import { computed, h, markRaw, onMounted, ref, watch } from "vue";
import { useMessage } from "naive-ui";
import type { DataTableColumns } from "naive-ui";
import {
  ChevronForwardOutline,
  CopyOutline,
  MailOutline,
  PhonePortraitOutline,
  SettingsOutline,
} from "@vicons/ionicons5";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  api,
  formatUtime,
  type AccountTemplate,
  type PasswordEntry,
  type PasswordSummary,
} from "../api";
import {
  buildContactIndex,
  type ContactKind,
  type ContactNode,
  type RoleBucket,
} from "../utils/contactIndex";
import PasswordEditDialog from "../components/PasswordEditDialog.vue";
import TotpCell from "../components/TotpCell.vue";

const message = useMessage();

const data = ref<PasswordSummary[]>([]);
const loading = ref(false);

// --- 模板数据 ---
const templateMap = ref<Map<string, AccountTemplate>>(new Map());

async function loadTemplates() {
  try {
    const list = await api.listTemplates();
    const map = new Map<string, AccountTemplate>();
    for (const t of list) map.set(t.id, t);
    templateMap.value = map;
  } catch { /* 静默 */ }
}

// --- 索引 ---
const contactIndex = computed(() => buildContactIndex(data.value));

const kindGroups = computed(() => [
  {
    kind: "phone" as ContactKind,
    title: "手机",
    unit: "个手机号",
    icon: markRaw(PhonePortraitOutline),
    nodes: contactIndex.value.phones,
  },
  {
    kind: "email" as ContactKind,
    title: "邮箱",
    unit: "个邮箱",
    icon: markRaw(MailOutline),
    nodes: contactIndex.value.emails,
  },
]);

// --- 展开状态（localStorage 持久化） ---
const EXPANDED_KEY = "ajot_contact_browse_expanded_v1";

function loadExpanded(): Set<string> {
  try {
    const raw = localStorage.getItem(EXPANDED_KEY);
    if (raw) {
      const arr = JSON.parse(raw);
      if (Array.isArray(arr)) {
        return new Set(arr.filter((x): x is string => typeof x === "string"));
      }
    }
  } catch {
    /* ignore */
  }
  return new Set();
}

const expanded = ref<Set<string>>(loadExpanded());

watch(expanded, (s) => {
  localStorage.setItem(EXPANDED_KEY, JSON.stringify([...s]));
});

function nodeKey(kind: ContactKind, node: ContactNode): string {
  return `${kind}:${node.key}`;
}

function isOpen(kind: ContactKind, node: ContactNode): boolean {
  return expanded.value.has(nodeKey(kind, node));
}

/** 清掉已不存在的节点 key，避免持久化状态无限增长 */
function pruneExpanded() {
  const valid = new Set<string>();
  for (const g of kindGroups.value) {
    for (const node of g.nodes) valid.add(nodeKey(g.kind, node));
  }
  const next = new Set([...expanded.value].filter((k) => valid.has(k)));
  if (next.size !== expanded.value.size) expanded.value = next;
}

// --- 列配置 ---

interface ColumnConfig {
  key: string;
  label: string;
  fixed?: boolean; // fixed 列不可隐藏
}

const allColumnConfigs: ColumnConfig[] = [
  { key: "role", label: "分类" },
  { key: "name", label: "名称" },
  { key: "userID", label: "账号", fixed: true },
  { key: "url", label: "网址" },
  { key: "email", label: "邮箱" },
  { key: "phone", label: "手机" },
  { key: "desc", label: "备注" },
  { key: "totp", label: "2FA" },
  { key: "utime", label: "更新时间" },
];

const COLUMNS_KEY = "ajot_contact_browse_columns_v1";
const DEFAULT_VISIBLE_KEYS = ["name", "userID", "url", "desc"];

function loadVisibleKeys(): string[] {
  try {
    const raw = localStorage.getItem(COLUMNS_KEY);
    if (raw) {
      const arr = JSON.parse(raw);
      if (Array.isArray(arr) && arr.length) {
        return arr.filter((x): x is string => typeof x === "string");
      }
    }
  } catch {
    /* ignore */
  }
  return [...DEFAULT_VISIBLE_KEYS];
}

const visibleKeys = ref<string[]>(loadVisibleKeys());

function toggleColumn(colKey: string) {
  const cfg = allColumnConfigs.find((c) => c.key === colKey);
  if (cfg?.fixed) return;
  const cur = [...visibleKeys.value];
  const idx = cur.indexOf(colKey);
  if (idx >= 0) cur.splice(idx, 1);
  else cur.push(colKey);
  visibleKeys.value = cur;
  localStorage.setItem(COLUMNS_KEY, JSON.stringify(cur));
}

// --- 行操作 ---

function displayName(row: PasswordSummary): string {
  if (row.userID) return row.userID;
  if (row.url) return row.url;
  return `#${row.id}`;
}

async function handleCopyUsername(row: PasswordSummary) {
  if (!row.userID) return;
  try {
    await writeText(row.userID);
    message.success("账号已复制到剪贴板");
  } catch (e: any) {
    message.error(`复制失败: ${e}`);
  }
}

async function handleOpenUrl(row: PasswordSummary) {
  if (!row.url) return;
  try {
    const raw = row.url.trim();
    const normalized = /^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(raw) ? raw : `https://${raw}`;
    await openUrl(normalized);
  } catch (e: any) {
    message.error(`打开失败: ${e}`);
  }
}

async function copyValue(value: string) {
  if (!value) return;
  try {
    await writeText(value);
    message.success(`已复制：${value}`);
  } catch (e: any) {
    message.error(`复制失败: ${e}`);
  }
}

// --- 列定义 ---

function buildColumns(
  visible: string[],
  tpl?: AccountTemplate
): DataTableColumns<PasswordSummary> {
  const all: DataTableColumns<PasswordSummary> = [
    { title: "分类", key: "role", width: 80 },
    { title: "名称", key: "name", width: 160, ellipsis: { tooltip: true } },
    {
      title: "账号",
      key: "userID",
      width: 200,
      render(row) {
        return h(
          "span",
          {
            style: "cursor: pointer;",
            title: "点击复制账号",
            onClick: (e: MouseEvent) => {
              e.stopPropagation();
              handleCopyUsername(row);
            },
          },
          displayName(row)
        );
      },
    },
    {
      title: "网址",
      key: "url",
      width: 220,
      ellipsis: { tooltip: true },
      render(row) {
        if (!row.url) return "";
        return h(
          "span",
          {
            style: "cursor: pointer; color: var(--n-color-primary, #18a058);",
            title: "点击打开",
            onClick: (e: MouseEvent) => {
              e.stopPropagation();
              handleOpenUrl(row);
            },
          },
          row.url
        );
      },
    },
    { title: "邮箱", key: "email", width: 180, ellipsis: { tooltip: true } },
    { title: "手机", key: "phone", width: 130, ellipsis: { tooltip: true } },
    { title: "备注", key: "desc", ellipsis: { tooltip: true } },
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
      title: "更新时间",
      key: "utime",
      width: 170,
      render: (row) => formatUtime(row.utime),
    },
  ];
  let cols = all.filter((c: any) => visible.includes(c.key));
  // 桶内只用一种模板时，追加模板字段列
  if (tpl && tpl.fields.length) {
    const tplCols: DataTableColumns<PasswordSummary> = tpl.fields.map((f) => ({
      title: f.label,
      key: `_tpl_${f.key}`,
      width: 140,
      ellipsis: { tooltip: true },
      render(row: PasswordSummary) {
        if (!row.template_id) return "";
        const cached = customFieldsCache.value.get(row.id);
        if (cached === undefined) {
          return h("span", { style: "color: var(--n-text-color-3); font-size: 12px;" }, "…");
        }
        const val = cached[f.key] || "";
        if (f.field_type === "secret" && val) return "••••";
        return val;
      },
    }));
    cols = [...cols, ...tplCols];
  }
  return cols;
}

// --- 扩展字段缓存（用于模板列渲染） ---
const customFieldsCache = ref<Map<number, Record<string, string>>>(new Map());

async function loadCustomFields(entries: PasswordSummary[], tpl?: AccountTemplate) {
  // 模板字段可能已填写但 has_custom_fields 未标记，故有模板关联的也加载
  const toLoad = entries.filter(
    (e) => !customFieldsCache.value.has(e.id) && (e.has_custom_fields || (tpl && e.template_id))
  );
  if (!toLoad.length) return;
  const BATCH = 10;
  for (let i = 0; i < toLoad.length; i += BATCH) {
    const batch = toLoad.slice(i, i + BATCH);
    const results = await Promise.all(
      batch.map((e) => api.getPassword(e.id).catch(() => null))
    );
    const newMap = new Map(customFieldsCache.value);
    for (let j = 0; j < batch.length; j++) {
      // 无论是否有 custom_fields 都缓存，避免反复请求
      newMap.set(batch[j].id, results[j]?.custom_fields ?? {});
    }
    customFieldsCache.value = newMap;
  }
}

/** 桶内恰好只用一种模板时返回该模板 */
function soleTemplateOf(bucket: RoleBucket): AccountTemplate | undefined {
  const ids = new Set<string>();
  for (const e of bucket.entries) {
    if (e.template_id) ids.add(e.template_id);
  }
  if (ids.size !== 1) return undefined;
  const [soleId] = ids;
  return templateMap.value.get(soleId);
}

function toggleNode(kind: ContactKind, node: ContactNode) {
  const key = nodeKey(kind, node);
  const s = new Set(expanded.value);
  if (s.has(key)) {
    s.delete(key);
  } else {
    s.add(key);
    for (const bucket of node.roles) {
      void loadCustomFields(bucket.entries, soleTemplateOf(bucket));
    }
  }
  expanded.value = s;
}

function rowProps(row: PasswordSummary) {
  return {
    onDblclick: (e: MouseEvent) => {
      const sel = window.getSelection();
      if (sel) sel.removeAllRanges();
      e.preventDefault();
      openEdit(row);
    },
    style: "cursor: default; user-select: none;",
  };
}

// --- 编辑对话框 ---

const showEditDialog = ref(false);
const editEntry = ref<PasswordEntry | null>(null);

async function openEdit(row: PasswordSummary) {
  try {
    editEntry.value = await api.getPassword(row.id);
    showEditDialog.value = true;
  } catch (e: any) {
    message.error(`加载失败: ${e}`);
  }
}

async function loadData() {
  loading.value = true;
  try {
    data.value = await api.listPasswords();
  } catch (e: any) {
    message.error(`加载失败: ${e}`);
  } finally {
    loading.value = false;
  }
}

onMounted(async () => {
  await Promise.all([loadData(), loadTemplates()]);
  pruneExpanded();
  // 刷新后仍处于展开状态的节点，补加载模板扩展字段
  for (const g of kindGroups.value) {
    for (const node of g.nodes) {
      if (!isOpen(g.kind, node)) continue;
      for (const bucket of node.roles) {
        void loadCustomFields(bucket.entries, soleTemplateOf(bucket));
      }
    }
  }
});
</script>

<template>
  <div class="contact-browse">
    <div class="toolbar">
      <span class="hint">点击号码展开，双击行进入编辑；同一账号可出现在多个号码下；账号本身是已有手机号/邮箱的未绑定账号会并入对应号码下</span>
      <n-popover trigger="click" placement="bottom-end">
        <template #trigger>
          <n-button quaternary circle size="small" title="列设置">
            <template #icon>
              <n-icon><SettingsOutline /></n-icon>
            </template>
          </n-button>
        </template>
        <div style="min-width: 120px">
          <div
            v-for="cfg in allColumnConfigs"
            :key="cfg.key"
            style="padding: 4px 0"
          >
            <n-checkbox
              :checked="visibleKeys.includes(cfg.key)"
              :disabled="cfg.fixed"
              @update:checked="toggleColumn(cfg.key)"
            >
              {{ cfg.label }}
            </n-checkbox>
          </div>
        </div>
      </n-popover>
    </div>

    <section v-for="g in kindGroups" :key="g.kind" class="kind-card">
      <header class="kind-head">
        <n-icon :size="16"><component :is="g.icon" /></n-icon>
        <span class="kind-title">{{ g.title }}</span>
        <span class="kind-count">{{ g.nodes.length }} {{ g.unit }}</span>
      </header>

      <div v-if="g.nodes.length" class="node-list">
        <div v-for="node in g.nodes" :key="node.key" class="node">
          <div class="node-head" @click="toggleNode(g.kind, node)">
            <n-icon class="caret" :class="{ open: isOpen(g.kind, node) }" :size="14">
              <ChevronForwardOutline />
            </n-icon>
            <span class="node-value" :title="node.display">{{ node.display }}</span>
            <span
              v-if="node.variants.length"
              class="variant-badge"
              :title="`其他写法：${node.variants.join('、')}`"
            >
              {{ node.variants.length + 1 }} 种写法
            </span>
            <span class="node-count">{{ node.entries.length }} 个账号</span>
            <span v-if="node.roles.length > 1" class="node-roles">
              {{ node.roles.map((b) => b.label).join(" / ") }}
            </span>
            <n-button
              quaternary
              circle
              size="tiny"
              class="copy-btn"
              title="复制"
              @click.stop="copyValue(node.display)"
            >
              <template #icon>
                <n-icon><CopyOutline /></n-icon>
              </template>
            </n-button>
          </div>

          <div v-if="isOpen(g.kind, node)" class="node-body">
            <!-- 只涉及一个 role 时隐藏身份层，直接平铺账号表 -->
            <n-data-table
              v-if="node.roles.length === 1"
              :columns="buildColumns(visibleKeys, soleTemplateOf(node.roles[0]))"
              :data="node.roles[0].entries"
              :bordered="false"
              size="small"
              :row-props="rowProps"
            />
            <template v-else>
              <div
                v-for="bucket in node.roles"
                :key="bucket.role"
                class="role-block"
              >
                <div class="role-head">
                  <span class="role-name">{{ bucket.label }}</span>
                  <span class="role-count">{{ bucket.entries.length }} 条</span>
                </div>
                <n-data-table
                  :columns="buildColumns(visibleKeys, soleTemplateOf(bucket))"
                  :data="bucket.entries"
                  :bordered="false"
                  size="small"
                  :row-props="rowProps"
                />
              </div>
            </template>
          </div>
        </div>
      </div>
      <div v-else class="empty">无{{ g.title }}记录</div>
    </section>

    <section v-if="contactIndex.unbound.length" class="kind-card">
      <header class="kind-head">
        <span class="kind-title">未绑定联系方式</span>
        <span class="kind-count">{{ contactIndex.unbound.length }} 个账号</span>
      </header>
      <div class="node-body">
        <n-data-table
          :columns="buildColumns(visibleKeys)"
          :data="contactIndex.unbound"
          :bordered="false"
          size="small"
          :row-props="rowProps"
        />
      </div>
    </section>

    <n-empty
      v-if="!loading && !data.length"
      description="暂无账号数据"
      style="padding: 60px 0"
    />

    <PasswordEditDialog
      :show="showEditDialog"
      :edit-entry="editEntry"
      @update:show="showEditDialog = $event"
      @saved="loadData"
    />
  </div>
</template>

<style scoped>
.contact-browse {
  height: 100%;
  overflow-y: auto;
  padding: 0 4px;
}

.toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 12px 16px;
  margin-bottom: 14px;
  background: var(--app-card-bg);
  border: 1px solid var(--app-card-border);
  border-radius: 10px;
  box-shadow: var(--app-shadow-sm);
  backdrop-filter: blur(8px);
  position: sticky;
  top: 0;
  z-index: 10;
}

.toolbar .hint {
  color: var(--n-text-color-3, #999);
  font-size: 12px;
  opacity: 0.8;
}

.kind-card {
  background: var(--app-card-bg);
  border: 1px solid var(--app-card-border);
  border-radius: 10px;
  box-shadow: var(--app-shadow-sm);
  backdrop-filter: blur(8px);
  overflow: hidden;
  margin-bottom: 14px;
}

.kind-head {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 10px 14px;
  border-bottom: 1px solid var(--app-border-color);
}

.kind-title {
  font-size: 14px;
  font-weight: 600;
  letter-spacing: -0.01em;
}

.kind-count {
  font-size: 12px;
  color: var(--n-text-color-3, #999);
}

.node + .node {
  border-top: 1px solid var(--app-border-color);
}

.node-head {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 14px;
  cursor: pointer;
  user-select: none;
  transition: background 0.15s ease;
}

.node-head:hover {
  background: var(--n-color-target, rgba(0, 0, 0, 0.04));
}

.caret {
  color: var(--n-text-color-3, #999);
  transition: transform 0.2s ease;
  flex: none;
}

.caret.open {
  transform: rotate(90deg);
}

.node-value {
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 13px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.variant-badge {
  flex: none;
  padding: 0 6px;
  border-radius: 8px;
  background: var(--app-border-color, rgba(0, 0, 0, 0.08));
  color: var(--n-text-color-3, #999);
  font-size: 11px;
}

.node-count {
  flex: none;
  font-size: 12px;
  color: var(--n-text-color-3, #999);
}

.node-roles {
  flex: 1;
  min-width: 0;
  font-size: 12px;
  color: var(--n-text-color-3, #999);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.copy-btn {
  flex: none;
  opacity: 0;
  transition: opacity 0.15s ease;
}

.node-head:hover .copy-btn {
  opacity: 1;
}

.node-body {
  padding: 0 14px 10px 36px;
}

.role-block + .role-block {
  margin-top: 10px;
}

.role-head {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 4px 0;
}

.role-name {
  font-size: 12px;
  font-weight: 600;
  color: var(--n-text-color-2, #666);
}

.role-count {
  font-size: 11px;
  color: var(--n-text-color-3, #999);
}

.empty {
  padding: 18px 14px;
  font-size: 12px;
  color: var(--n-text-color-3, #999);
  text-align: center;
}
</style>
