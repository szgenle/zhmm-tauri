<script setup lang="ts">
import { computed, reactive, ref, watch } from "vue";
import { useDialog, useMessage } from "naive-ui";
import { DiceOutline, PricetagsOutline, SparklesOutline } from "@vicons/ionicons5";
import {
  api,
  type AccountTemplate,
  type PasswordEntry,
  type PasswordInput,
  type TemplateField,
} from "../api";
import PasswordStrengthBar from "./PasswordStrengthBar.vue";
import RandomPasswordDialog from "./RandomPasswordDialog.vue";
import AddRoleDialog from "./AddRoleDialog.vue";
import TagPickerDialog from "./TagPickerDialog.vue";
import TemplateFieldInput from "./TemplateFieldInput.vue";
import AssemblyPickerDialog from "./AssemblyPickerDialog.vue";
import {
  pickRecommendation,
  type MatchResult,
} from "../utils/templateMatcher";
import { BUILTIN_MODULES, type FieldModule } from "../utils/builtinModules";
import TotpSetupDrawer from "./TotpSetupDrawer.vue";
import { handleDragRegionMouseDown } from "../utils/windowDrag";

const props = defineProps<{
  show: boolean;
  editEntry: PasswordEntry | null; // null = 新增模式
  prefillEntry?: PasswordEntry | null; // 仅在新增模式下生效，用于克隆等场景的预填
}>();

const emit = defineEmits<{
  (e: "update:show", v: boolean): void;
  (e: "saved"): void;
}>();

const message = useMessage();
const dialog = useDialog();

const editing = ref(false);
const form = reactive<Required<PasswordInput>>({
  role: "个人",
  name: "",
  userID: "",
  pwd: "",
  phone: "",
  email: "",
  url: "",
  desc: "",
  tags: [] as string[],
  totp_secret: "",
  totp_algo: "",
  totp_digits: 6,
  totp_period: 30,
  template_id: "",
  custom_fields: {} as Record<string, string>,
});

// 模板状态：模板在装配弹窗中单选，选中即写入 template_id（列表页据此渲染扩展字段列）
const templates = ref<AccountTemplate[]>([]);
const currentTemplate = computed<AccountTemplate | null>(() =>
  templates.value.find((t) => t.id === form.template_id) || null,
);
/** 当前模板字段是否已有数据（装配弹窗「已填」标记；totp 四件套不计入） */
const filledTemplateIds = computed<string[]>(() =>
  currentTemplate.value && hasPlainData(currentTemplate.value.fields)
    ? [currentTemplate.value.id]
    : [],
);

// 模板自动识别：根据 url / name / role / desc 实时评分；
// 命中后在表单顶部提示一键装配，同时在装配弹窗内置顶标记
const recommendation = computed<MatchResult | null>(() => {
  if (!templates.value.length) return null;
  // 已选中同一推荐或被用户主动选了其他模板时不提示
  return pickRecommendation(templates.value, {
    url: form.url,
    name: form.name,
    role: form.role,
    desc: form.desc,
    userID: form.userID,
  });
});
// 本会话内被用户「忽略」过的推荐模板 id（仅 dialog 生命周期）
const dismissedRecommendIds = ref<Set<string>>(new Set());
const showRecommendation = computed<boolean>(() => {
  const r = recommendation.value;
  if (!r) return false;
  // 用户已选中任何模板时都不提示（避免覆盖明确选择）
  if (form.template_id) return false;
  if (dismissedRecommendIds.value.has(r.template.id)) return false;
  return true;
});
function applyRecommendation() {
  const r = recommendation.value;
  if (!r) return;
  form.template_id = r.template.id;
}
function dismissRecommendation() {
  const r = recommendation.value;
  if (!r) return;
  dismissedRecommendIds.value.add(r.template.id);
}
/** 装配弹窗内推荐标记的原因文案 */
const recommendReason = computed(
  () => recommendation.value?.reasons[0] || "",
);

// ===== 装配（模板单选 + 数据模组多选） =====
// 模板装配状态落条目 template_id；模组装配状态不落盘：打开时从条目数据反推，保存时由数据本身说话
const assembledModuleIds = ref<Set<string>>(new Set());
const showAssemblyPicker = ref(false);

/** 字段组中是否有已填的普通字段（totp 四件套单独裁决，见 onAssemblyConfirm） */
function hasPlainData(fields: TemplateField[]): boolean {
  return fields.some(
    (f) => f.field_type !== "totp" && !!form.custom_fields[f.key],
  );
}

/** 模组是否有已填数据（totp 字段看密钥，普通字段看 custom_fields） */
function moduleHasData(mod: FieldModule): boolean {
  return (
    (mod.fields.some((f) => f.field_type === "totp") && !!form.totp_secret) ||
    hasPlainData(mod.fields)
  );
}

/** 从条目数据反推装配状态（有数据的模组视为已装配） */
function detectAssembledModules(): Set<string> {
  return new Set(BUILTIN_MODULES.filter((m) => moduleHasData(m)).map((m) => m.id));
}

const assembledModules = computed<FieldModule[]>(() =>
  BUILTIN_MODULES.filter((m) => assembledModuleIds.value.has(m.id))
);
const assembledModuleIdList = computed(() =>
  assembledModules.value.map((m) => m.id)
);
const filledModuleIds = computed(() =>
  assembledModules.value.filter((m) => moduleHasData(m)).map((m) => m.id)
);

/** 模板字段中的普通字段（totp 类型由 TOTP 配置区统一渲染） */
const tplPlainFields = computed<TemplateField[]>(() =>
  (currentTemplate.value?.fields || []).filter((f) => f.field_type !== "totp")
);

/** 模组中需要独立渲染的字段：剔除 totp（由 TOTP 配置区承载）与被当前模板覆盖的 key（模板优先） */
function modulePlainFields(mod: FieldModule): TemplateField[] {
  const tplKeys = new Set((currentTemplate.value?.fields || []).map((f) => f.key));
  return mod.fields.filter((f) => f.field_type !== "totp" && !tplKeys.has(f.key));
}

/** 需要独立小节的模组（字段全被模板覆盖或纯 totp 模组时不渲染小节） */
const sectionModules = computed<FieldModule[]>(() =>
  assembledModules.value.filter((m) => modulePlainFields(m).length > 0)
);

/** TOTP 配置区激活：当前模板含 totp 字段，或装配了含 totp 字段的模组 */
const totpActive = computed(
  () =>
    (currentTemplate.value?.fields || []).some((f) => f.field_type === "totp") ||
    assembledModules.value.some((m) => m.fields.some((f) => f.field_type === "totp"))
);

/** 清除字段组的普通字段数据；totp 由装配结果统一裁决（见 onAssemblyConfirm） */
function clearPlainFields(fields: TemplateField[]) {
  for (const f of fields) {
    if (f.field_type !== "totp") delete form.custom_fields[f.key];
  }
}

function resetTotp() {
  form.totp_secret = "";
  form.totp_algo = "";
  form.totp_digits = 6;
  form.totp_period = 30;
}

/**
 * 装配弹窗「确定」与 chip 移除的统一入口。
 * 模板单选变更 + 模组多选变更一起结算；被移除且含数据的项需确认后清除。
 * TOTP 四件套可能被模板与模组同时声明——装配后无任何声明方时才重置。
 */
function onAssemblyConfirm(next: {
  templateId: string;
  moduleIds: string[];
}) {
  const prevTpl = currentTemplate.value;
  const tplChanged = (prevTpl?.id || "") !== next.templateId;
  const nextModSet = new Set(next.moduleIds);
  const removedMods = assembledModules.value.filter(
    (m) => !nextModSet.has(m.id),
  );
  const nextTpl =
    templates.value.find((t) => t.id === next.templateId) || null;
  const nextMods = BUILTIN_MODULES.filter((m) => nextModSet.has(m.id));
  const totpStillNeeded =
    (nextTpl?.fields || []).some((f) => f.field_type === "totp") ||
    nextMods.some((m) =>
      m.fields.some((f) => f.field_type === "totp"),
    );

  const wipe: string[] = [];
  if (tplChanged && prevTpl && hasPlainData(prevTpl.fields)) {
    wipe.push(`模板「${prevTpl.name}」的字段`);
  }
  for (const m of removedMods) {
    if (hasPlainData(m.fields)) wipe.push(`模组「${m.name}」`);
  }
  if (!totpStillNeeded && form.totp_secret) wipe.push("两步验证配置");

  const apply = () => {
    if (tplChanged && prevTpl) clearPlainFields(prevTpl.fields);
    for (const m of removedMods) clearPlainFields(m.fields);
    if (!totpStillNeeded) resetTotp();
    form.template_id = next.templateId;
    assembledModuleIds.value = nextModSet;
  };

  if (wipe.length === 0) {
    apply();
    return;
  }
  dialog.warning({
    title: "移除装配",
    content: `将同时清除：${wipe.join("、")}。确定继续？`,
    positiveText: "移除并清除",
    negativeText: "取消",
    onPositiveClick: apply,
  });
}

/** 装配 chip 上的快捷移除 */
function removeModule(mod: FieldModule) {
  onAssemblyConfirm({
    templateId: form.template_id,
    moduleIds: assembledModuleIdList.value.filter((id) => id !== mod.id),
  });
}
function removeTemplate() {
  onAssemblyConfirm({
    templateId: "",
    moduleIds: assembledModuleIdList.value,
  });
}

// TOTP 配置抽屉：从主表单拆出，避免表单过长把底部按钮挤出屏幕
const showTotpDrawer = ref(false);
const totpInitial = computed(() => ({
  secret: form.totp_secret,
  algo: form.totp_algo,
  digits: form.totp_digits,
  period: form.totp_period,
}));
const totpSummary = computed(() => {
  if (!form.totp_secret) return "";
  const algo = form.totp_algo || "SHA1";
  return `${algo} · ${form.totp_digits} 位 · ${form.totp_period} 秒`;
});

function onTotpConfirm(v: { secret: string; algo: string; digits: number; period: number }) {
  form.totp_secret = v.secret;
  form.totp_algo = v.algo;
  form.totp_digits = v.digits;
  form.totp_period = v.period;
}

// otpauth 导入时服务方携带的账号名，仅在表单账号为空时回填
function onSuggestUserId(v: string) {
  if (!form.userID?.trim()) form.userID = v;
}

// 随机密码对话框
const showRandomPwdDialog = ref(false);

function onRandomPwdConfirm(pwd: string) {
  form.pwd = pwd;
  showRandomPwdDialog.value = false;
}

// 新建类别对话框
const showAddRoleDialog = ref(false);
const roleOptions = ref<{ label: string; value: string }[]>([
  { label: "个人", value: "个人" },
  { label: "工作", value: "工作" },
  { label: "其它", value: "其它" },
]);

// 标签选择器对话框
const showTagPicker = ref(false);
const vaultKey = ref("");
const RECENT_TAGS_LIMIT = 30;

function recentTagsKey(): string {
  const k = vaultKey.value || "__default__";
  return `ajot:recent-tags:${k}`;
}

function pushToRecentTags(tags: string[]) {
  if (!tags || tags.length === 0) return;
  try {
    const key = recentTagsKey();
    const raw = localStorage.getItem(key);
    let list: string[] = [];
    if (raw) {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed)) {
        list = parsed.filter((x: unknown): x is string => typeof x === "string");
      }
    }
    // 新使用的提到最前；保留先后顺序
    for (let i = tags.length - 1; i >= 0; i--) {
      const t = (tags[i] || "").trim();
      if (!t) continue;
      const idx = list.indexOf(t);
      if (idx >= 0) list.splice(idx, 1);
      list.unshift(t);
    }
    if (list.length > RECENT_TAGS_LIMIT) list.length = RECENT_TAGS_LIMIT;
    localStorage.setItem(key, JSON.stringify(list));
  } catch {
    // 忽略 localStorage 错误
  }
}

function onAddRoleSuccess(role: string) {
  if (!roleOptions.value.find((o) => o.value === role)) {
    roleOptions.value = [...roleOptions.value, { label: role, value: role }];
  }
  form.role = role;
  message.success(`已新建类别「${role}」`);
}

// 监听 show 变化，初始化表单
watch(
  () => props.show,
  (visible) => {
    if (!visible) {
      showTotpDrawer.value = false;
      showAssemblyPicker.value = false;
      return;
    }
    const source = props.editEntry || props.prefillEntry || null;
    if (source) {
      const e = source;
      form.role = e.role || "个人";
      form.name = e.name || "";
      form.userID = e.userID;
      form.pwd = e.pwd;
      form.phone = e.phone;
      form.email = e.email;
      form.url = e.url;
      form.desc = e.desc;
      form.tags = [...e.tags];
      form.totp_secret = e.totp_secret;
      form.totp_algo = e.totp_algo;
      form.totp_digits = e.totp_digits || 6;
      form.totp_period = e.totp_period || 30;
      form.template_id = e.template_id || "";
      form.custom_fields = { ...(e.custom_fields || {}) };
    } else {
      resetForm();
    }
    assembledModuleIds.value = detectAssembledModules();
    dismissedRecommendIds.value = new Set();
    loadRoles();
    loadTemplates();
    loadVaultKey();
  }
);

// 网址自动建议标签（防抖 + 手动触发）
const suggestingTags = ref(false);

async function runUrlSuggest(showToast = false) {
  const trimmed = (form.url || "").trim();
  if (!trimmed) {
    if (showToast) message.warning("请先填写网址");
    return;
  }
  suggestingTags.value = true;
  try {
    const suggestion = await api.suggestSite(trimmed);
    // 名称为空时，用词典建议名称自动回填
    if (suggestion.name && !form.name?.trim()) {
      form.name = suggestion.name;
    }
    let added = 0;
    if (suggestion.matched && suggestion.tags.length > 0) {
      const existing = new Set(form.tags);
      for (const t of suggestion.tags) {
        if (!existing.has(t)) {
          form.tags.push(t);
          existing.add(t);
          added += 1;
        }
      }
    }
    if (showToast) {
      if (added > 0) {
        message.success(`已自动追加 ${added} 个标签`);
      } else if (suggestion.matched) {
        message.info("已有相关标签，无需追加");
      } else {
        message.info("词典中暂无该网址的标签建议");
      }
    }
  } catch (e) {
    if (showToast) message.error(`获取建议失败: ${e}`);
    // 自动模式静默忽略
  } finally {
    suggestingTags.value = false;
  }
}

let urlSuggestTimer: ReturnType<typeof setTimeout> | null = null;
watch(
  () => form.url,
  (newUrl) => {
    if (urlSuggestTimer) clearTimeout(urlSuggestTimer);
    if (!(newUrl || "").trim()) return;
    urlSuggestTimer = setTimeout(() => runUrlSuggest(false), 600);
  }
);

function resetForm() {
  form.role = "个人";
  form.name = "";
  form.userID = "";
  form.pwd = "";
  form.phone = "";
  form.email = "";
  form.url = "";
  form.desc = "";
  form.tags = [];
  form.totp_secret = "";
  form.totp_algo = "";
  form.totp_digits = 6;
  form.totp_period = 30;
  form.template_id = "";
  form.custom_fields = {};
}

async function handleSave() {
  if (!form.name?.trim() && !form.userID?.trim() && !form.url?.trim()) {
    message.error("请至少填写名称、账号或网址");
    return;
  }
  editing.value = true;
  try {
    // 保留所有已填的 custom_fields（含当前模板/模组未声明的孤儿 key）：
    // 模板删字段/切换模板后，旧数据转为「不渲染但保留」，重建同 key 字段即可恢复显示；
    // 数据清除只走显式途径——字段清空（空值不传）或移除模组确认
    const trimmedCustom: Record<string, string> = {};
    for (const [k, v] of Object.entries(form.custom_fields || {})) {
      const val = (v ?? "").toString();
      if (!val) continue;
      trimmedCustom[k] = val;
    }
    const payload: PasswordInput = {
      ...form,
      custom_fields: trimmedCustom,
    };
    if (props.editEntry) {
      await api.updatePassword(props.editEntry.id, payload);
      message.success("已更新");
    } else {
      await api.addPassword(payload);
      message.success("已添加");
    }
    pushToRecentTags(form.tags);
    emit("update:show", false);
    emit("saved");
  } catch (e: any) {
    message.error(`保存失败: ${e}`);
  } finally {
    editing.value = false;
  }
}

async function loadRoles() {
  try {
    const roles = await api.listRoles();
    roleOptions.value = roles.map((r) => ({ label: r, value: r }));
  } catch {
    // 失败时保留默认
  }
}

async function loadTemplates() {
  try {
    templates.value = await api.listTemplates();
  } catch {
    templates.value = [];
  }
}

async function loadVaultKey() {
  try {
    const status = await api.vaultStatus();
    vaultKey.value = status.current_path || "";
  } catch {
    vaultKey.value = "";
  }
}

function onTagPickerUpdate(next: string[]) {
  form.tags = next;
}
</script>

<template>
  <n-modal
    :show="show"
    preset="card"
    :mask-closable="false"
    style="width: 560px; max-height: 88vh; display: flex; flex-direction: column"
    content-style="flex: 1 1 auto; min-height: 0; overflow-y: auto"
    @update:show="emit('update:show', $event)"
  >
    <template #header>
      <div style="user-select: none" @mousedown="handleDragRegionMouseDown">
        {{ editEntry ? '编辑账号' : '添加账号' }}
      </div>
    </template>
    <n-form label-placement="left" label-width="72">
      <n-form-item label="分类">
        <n-input-group>
          <n-select
            v-model:value="form.role"
            :options="roleOptions"
            filterable
            placeholder="选择类别"
            style="flex: 1"
          />
          <n-button @click="showAddRoleDialog = true" title="新建类别">
            + 新建
          </n-button>
        </n-input-group>
      </n-form-item>
      <n-form-item label="装配">
        <div style="display: flex; align-items: center; flex-wrap: wrap; gap: 6px; width: 100%">
          <n-tag
            v-if="currentTemplate"
            size="small"
            type="info"
            :bordered="false"
            closable
            @close="removeTemplate"
          >
            {{ currentTemplate.icon }} {{ currentTemplate.name }}
          </n-tag>
          <n-tag
            v-for="mod in assembledModules"
            :key="mod.id"
            size="small"
            :bordered="false"
            closable
            @close="removeModule(mod)"
          >
            {{ mod.icon }} {{ mod.name }}
          </n-tag>
          <n-button size="small" secondary @click="showAssemblyPicker = true">
            + 装配
          </n-button>
        </div>
      </n-form-item>
      <n-alert
        v-if="showRecommendation"
        type="info"
        :show-icon="false"
        style="margin: -4px 0 12px 72px; padding: 6px 12px"
      >
        <div style="display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap;font-size:13px">
          <span>
            识别到可能是「{{ recommendation!.template.icon ? recommendation!.template.icon + ' ' : '' }}{{ recommendation!.template.name }}」账号，装配对应模板？
            <span style="color:var(--n-text-color-3);font-size:12px;margin-left:4px">（{{ recommendation!.reasons[0] }}）</span>
          </span>
          <n-space :size="6">
            <n-button size="tiny" type="primary" @click="applyRecommendation">装配</n-button>
            <n-button size="tiny" quaternary @click="dismissRecommendation">忽略</n-button>
          </n-space>
        </div>
      </n-alert>
      <n-form-item label="网址">
        <n-input v-model:value="form.url" placeholder="https://..." />
      </n-form-item>
      <n-form-item label="名称">
        <n-input v-model:value="form.name" placeholder="例如：微信、招商银行、GitHub" />
      </n-form-item>
      <n-form-item label="账号">
        <n-input v-model:value="form.userID" placeholder="例如：alice@example.com" />
      </n-form-item>
      <n-form-item label="密码">
        <div style="width: 100%">
          <n-input-group>
            <n-input
              v-model:value="form.pwd"
              type="password"
              show-password-on="click"
              style="flex: 1"
            />
            <n-button @click="showRandomPwdDialog = true" title="生成随机密码">
              <template #icon><n-icon><DiceOutline /></n-icon></template>
            </n-button>
          </n-input-group>
          <PasswordStrengthBar :password="form.pwd" />
        </div>
      </n-form-item>
      <n-form-item label="手机">
        <n-input v-model:value="form.phone" />
      </n-form-item>
      <n-form-item label="邮箱">
        <n-input v-model:value="form.email" />
      </n-form-item>
      <n-form-item label="标签">
        <div style="display: flex; align-items: flex-start; gap: 8px; width: 100%">
          <n-dynamic-tags v-model:value="form.tags" style="flex: 1" />
          <n-button
            size="small"
            secondary
            :loading="suggestingTags"
            :disabled="!form.url?.trim()"
            @click="runUrlSuggest(true)"
            title="根据网址自动匹配并追加标签"
          >
            <template #icon><n-icon><SparklesOutline /></n-icon></template>
            自动
          </n-button>
          <n-button
            size="small"
            secondary
            @click="showTagPicker = true"
            title="从已用标签中选择"
          >
            <template #icon><n-icon><PricetagsOutline /></n-icon></template>
            选择
          </n-button>
        </div>
      </n-form-item>
      <n-form-item label="备注">
        <n-input v-model:value="form.desc" type="textarea" :rows="3" />
      </n-form-item>
      <!-- 动态模板字段（v2.0+）；totp 类型由下方 TOTP 配置区统一渲染 -->
      <template v-if="tplPlainFields.length > 0">
        <n-divider style="margin: 12px 0 8px">
          {{ currentTemplate!.icon }} {{ currentTemplate!.name }} 业务字段
        </n-divider>
        <n-form-item
          v-for="f in tplPlainFields"
          :key="f.key"
          :label="f.label"
        >
          <TemplateFieldInput
            :field="f"
            :value="form.custom_fields[f.key] || ''"
            @update:value="(v: string) => (form.custom_fields[f.key] = v)"
          />
        </n-form-item>
      </template>
      <!-- 已装配的数据模组小节（totp 模组由下方 TOTP 配置区承载） -->
      <template v-for="mod in sectionModules" :key="mod.id">
        <n-divider style="margin: 12px 0 8px">{{ mod.icon }} {{ mod.name }}</n-divider>
        <n-form-item
          v-for="f in modulePlainFields(mod)"
          :key="f.key"
          :label="f.label"
        >
          <TemplateFieldInput
            :field="f"
            :value="form.custom_fields[f.key] || ''"
            @update:value="(v: string) => (form.custom_fields[f.key] = v)"
          />
        </n-form-item>
      </template>
      <!-- TOTP 配置区：模板含 totp 字段或装配了 TOTP 模组时显示 -->
      <template v-if="totpActive">
      <n-divider style="margin: 12px 0 8px">🔑 两步验证 (TOTP)</n-divider>
      <n-form-item label="状态" :show-feedback="false">
        <div style="display: flex; align-items: center; gap: 10px; width: 100%">
          <n-tag v-if="form.totp_secret" type="success" size="small" :bordered="false">
            已配置
          </n-tag>
          <n-tag v-else size="small" :bordered="false">未启用</n-tag>
          <span v-if="form.totp_secret" style="font-size: 12px; color: var(--n-text-color-3)">
            {{ totpSummary }}
          </span>
          <n-button
            size="small"
            secondary
            style="margin-left: auto"
            @click="showTotpDrawer = true"
          >
            {{ form.totp_secret ? "修改" : "设置" }}
          </n-button>
        </div>
      </n-form-item>
      </template>
    </n-form>
    <template #footer>
      <n-space justify="end">
        <n-button @click="emit('update:show', false)">取消</n-button>
        <n-button type="primary" :loading="editing" @click="handleSave">
          保存
        </n-button>
      </n-space>
    </template>
  </n-modal>

  <!-- 随机密码生成器 -->
  <n-modal
    v-model:show="showRandomPwdDialog"
    preset="card"
    title="生成随机密码"
    style="width: 480px"
  >
    <RandomPasswordDialog @confirm="onRandomPwdConfirm" />
  </n-modal>

  <!-- 新建类别对话框 -->
  <AddRoleDialog
    v-model:show="showAddRoleDialog"
    :existing-roles="roleOptions.map(o => o.value)"
    @success="onAddRoleSuccess"
  />

  <!-- 标签选择器 -->
  <TagPickerDialog
    v-model:show="showTagPicker"
    :selected-tags="form.tags"
    :vault-key="vaultKey"
    @update:selected-tags="onTagPickerUpdate"
  />

  <!-- TOTP 配置抽屉 -->
  <TotpSetupDrawer
    v-model:show="showTotpDrawer"
    :initial="totpInitial"
    @confirm="onTotpConfirm"
    @suggest-user-id="onSuggestUserId"
  />

  <!-- 装配弹窗：模板单选 + 数据模组多选 -->
  <AssemblyPickerDialog
    v-model:show="showAssemblyPicker"
    :templates="templates"
    :recommended-id="recommendation?.template.id || ''"
    :recommend-reason="recommendReason"
    :selected-template-id="form.template_id"
    :filled-template-ids="filledTemplateIds"
    :modules="BUILTIN_MODULES"
    :selected-modules="assembledModuleIdList"
    :filled-modules="filledModuleIds"
    @confirm="onAssemblyConfirm"
  />
</template>
