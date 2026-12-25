<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import { useMessage } from "naive-ui";
import { DiceOutline, PricetagsOutline, SparklesOutline } from "@vicons/ionicons5";
import {
  api,
  type AccountTemplate,
  type PasswordEntry,
  type PasswordInput,
} from "../api";
import PasswordStrengthBar from "./PasswordStrengthBar.vue";
import RandomPasswordDialog from "./RandomPasswordDialog.vue";
import AddRoleDialog from "./AddRoleDialog.vue";
import TagPickerDialog from "./TagPickerDialog.vue";
import {
  pickRecommendation,
  type MatchResult,
} from "../utils/templateMatcher";
import { decodeQrImage } from "../utils/qrDecode";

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

// 模板状态
const templates = ref<AccountTemplate[]>([]);
const templateOptions = computed(() => [
  { label: "无模板", value: "" },
  ...templates.value.map((t) => ({
    label: t.icon ? `${t.icon} ${t.name}` : t.name,
    value: t.id,
  })),
]);
const currentTemplate = computed<AccountTemplate | null>(() =>
  templates.value.find((t) => t.id === form.template_id) || null,
);

// 模板自动推荐（alpha.2）：根据 url / name / role / desc 实时评分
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

// TOTP 区域展开控制
const totpEnabled = ref(false);
const otpauthUri = ref("");

// 二维码图片识别（jsQR）：粘贴 / 拖拽 / 选图三个入口共用
const qrDecoding = ref(false);
const qrDragOver = ref(false);
const qrPreviewUrl = ref("");
const qrFileInput = ref<HTMLInputElement | null>(null);
let qrPreviewObjectUrl = "";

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
      clearQrPreview();
      qrDragOver.value = false;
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
      totpEnabled.value = !!e.totp_secret;
    } else {
      resetForm();
    }
    dismissedRecommendIds.value = new Set();
    loadRoles();
    loadTemplates();
    loadVaultKey();
  }
);

watch(totpEnabled, (v) => {
  if (!v) {
    form.totp_secret = "";
    form.totp_algo = "";
    form.totp_digits = 6;
    form.totp_period = 30;
    otpauthUri.value = "";
    clearQrPreview();
  }
});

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
  otpauthUri.value = "";
  totpEnabled.value = false;
}

async function handleSave() {
  if (!form.name?.trim() && !form.userID?.trim() && !form.url?.trim()) {
    message.error("请至少填写名称、账号或网址");
    return;
  }
  editing.value = true;
  try {
    // 只传当前模板声明过的 custom_fields key（避免切换模板后还带孤儿字段）
    const allowedKeys = currentTemplate.value
      ? new Set(currentTemplate.value.fields.map((f) => f.key))
      : null;
    const trimmedCustom: Record<string, string> = {};
    for (const [k, v] of Object.entries(form.custom_fields || {})) {
      const val = (v ?? "").toString();
      if (!val) continue;
      if (allowedKeys && !allowedKeys.has(k)) continue;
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

async function importOtpauth() {
  if (!otpauthUri.value.trim()) {
    message.error("请粘贴 otpauth:// URI");
    return;
  }
  try {
    const p = await api.parseOtpauth(otpauthUri.value.trim());
    form.totp_secret = p.secret;
    form.totp_algo = p.algo;
    form.totp_digits = p.digits;
    form.totp_period = p.period;
    totpEnabled.value = true;
    if (!form.userID && (p.label || p.issuer)) {
      form.userID = p.label || p.issuer;
    }
    otpauthUri.value = "";
    message.success("已导入 TOTP 配置");
  } catch (e: any) {
    message.error(`解析失败: ${e}`);
  }
}

// ===== 二维码图片识别：图片 → jsQR 解码 → 按内容形态分发 =====

function setQrPreview(file: Blob) {
  clearQrPreview();
  qrPreviewObjectUrl = URL.createObjectURL(file);
  qrPreviewUrl.value = qrPreviewObjectUrl;
}

function clearQrPreview() {
  if (qrPreviewObjectUrl) {
    URL.revokeObjectURL(qrPreviewObjectUrl);
    qrPreviewObjectUrl = "";
  }
  qrPreviewUrl.value = "";
}

/** 二维码识别仅在对话框打开且 TOTP 区展开时生效 */
function qrActive(): boolean {
  return props.show && totpEnabled.value;
}

function onDocumentPaste(e: ClipboardEvent) {
  if (!qrActive() || qrDecoding.value) return;
  const items = e.clipboardData?.items;
  if (!items) return;
  for (let i = 0; i < items.length; i++) {
    const item = items[i];
    if (item.kind === "file" && item.type.startsWith("image/")) {
      const file = item.getAsFile();
      // 粘贴的是图片（如截图）才拦截；纯文本粘贴走默认路径
      if (file) {
        e.preventDefault();
        void handleQrImage(file);
      }
      return;
    }
  }
}

function onDocumentDragOver(e: DragEvent) {
  if (!qrActive()) return;
  if (e.dataTransfer && Array.from(e.dataTransfer.types).includes("Files")) {
    e.preventDefault();
    qrDragOver.value = true;
  }
}

function onDocumentDragLeave() {
  qrDragOver.value = false;
}

function onDocumentDrop(e: DragEvent) {
  if (!qrActive()) return;
  e.preventDefault();
  qrDragOver.value = false;
  if (qrDecoding.value) return;
  const file = Array.from(e.dataTransfer?.files ?? []).find((f) =>
    f.type.startsWith("image/")
  );
  if (file) void handleQrImage(file);
}

function onQrFileChange(e: Event) {
  const input = e.target as HTMLInputElement;
  const file = input.files?.[0];
  if (file) void handleQrImage(file);
  // 清空以允许重复选择同一文件
  input.value = "";
}

async function handleQrImage(file: Blob) {
  if (qrDecoding.value) return;
  qrDecoding.value = true;
  try {
    setQrPreview(file);
    dispatchQrText(await decodeQrImage(file));
  } catch (e: any) {
    message.error(e?.message || "二维码识别失败");
  } finally {
    qrDecoding.value = false;
  }
}

/** 按二维码内容形态分发：otpauth 走一键导入；纯 Base32 密钥直接填入；Steam 私有格式明确提示 */
function dispatchQrText(text: string) {
  const t = text.trim();
  const lower = t.toLowerCase();
  if (lower.startsWith("otpauth://")) {
    otpauthUri.value = t;
    void importOtpauth();
    return;
  }
  if (lower.startsWith("steam://")) {
    message.error(
      "识别到 Steam 令牌：Steam 使用私有算法（5 位字母数字码），非标准 TOTP，暂不支持导入"
    );
    return;
  }
  // 少数服务的二维码里直接放 Base32 密钥文本
  const compact = t.replace(/[\s-]/g, "");
  if (compact.length >= 16 && /^[A-Za-z2-7]+=*$/.test(compact)) {
    form.totp_secret = t;
    message.success("二维码内为密钥文本，已填入（算法/位数/周期请按服务方说明核对）");
    return;
  }
  const head = t.length > 60 ? `${t.slice(0, 60)}…` : t;
  message.error(`二维码内容不是 TOTP 配置：${head}`);
}

onMounted(() => {
  document.addEventListener("paste", onDocumentPaste);
  document.addEventListener("dragover", onDocumentDragOver);
  document.addEventListener("dragleave", onDocumentDragLeave);
  document.addEventListener("drop", onDocumentDrop);
});
onBeforeUnmount(() => {
  document.removeEventListener("paste", onDocumentPaste);
  document.removeEventListener("dragover", onDocumentDragOver);
  document.removeEventListener("dragleave", onDocumentDragLeave);
  document.removeEventListener("drop", onDocumentDrop);
  clearQrPreview();
});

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
    :title="editEntry ? '编辑账号' : '添加账号'"
    style="width: 560px"
    @update:show="emit('update:show', $event)"
  >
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
      <n-form-item label="模板">
        <n-select
          v-model:value="form.template_id"
          :options="templateOptions"
          placeholder="可选：按账号类型附加业务字段"
        />
      </n-form-item>
      <n-alert
        v-if="showRecommendation"
        type="info"
        :show-icon="false"
        style="margin: -4px 0 12px 72px; padding: 6px 12px"
      >
        <div style="display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap;font-size:13px">
          <span>
            建议应用「{{ recommendation!.template.icon ? recommendation!.template.icon + ' ' : '' }}{{ recommendation!.template.name }}」模板
            <span style="color:var(--n-text-color-3);font-size:12px;margin-left:4px">（{{ recommendation!.reasons[0] }}）</span>
          </span>
          <n-space :size="6">
            <n-button size="tiny" type="primary" @click="applyRecommendation">应用</n-button>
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
      <!-- 动态模板字段（v2.0+） -->
      <template v-if="currentTemplate && currentTemplate.fields.length > 0">
        <n-divider style="margin: 12px 0 8px">
          {{ currentTemplate.icon }} {{ currentTemplate.name }} 业务字段
        </n-divider>
        <n-form-item
          v-for="f in currentTemplate.fields"
          :key="f.key"
          :label="f.label"
        >
          <n-input
            v-if="f.field_type === 'multiline'"
            :value="form.custom_fields[f.key] || ''"
            type="textarea"
            :rows="3"
            :placeholder="f.placeholder"
            @update:value="(v: string) => (form.custom_fields[f.key] = v)"
          />
          <n-input
            v-else-if="f.field_type === 'secret'"
            :value="form.custom_fields[f.key] || ''"
            type="password"
            show-password-on="click"
            :placeholder="f.placeholder"
            @update:value="(v: string) => (form.custom_fields[f.key] = v)"
          />
          <n-input
            v-else
            :value="form.custom_fields[f.key] || ''"
            :placeholder="f.placeholder"
            @update:value="(v: string) => (form.custom_fields[f.key] = v)"
          />
        </n-form-item>
      </template>
      <n-divider style="margin: 12px 0 8px">
        <n-checkbox v-model:checked="totpEnabled">两步验证 (TOTP)</n-checkbox>
      </n-divider>
      <template v-if="totpEnabled">
        <n-form-item label="otpauth">
          <n-input-group>
            <n-input
              v-model:value="otpauthUri"
              placeholder="粘贴 otpauth://totp/... 一键导入"
            />
            <n-button @click="importOtpauth">导入</n-button>
          </n-input-group>
        </n-form-item>
        <n-form-item label="二维码" :show-feedback="false">
          <div
            class="qr-dropzone"
            :class="{ 'qr-dropzone--over': qrDragOver }"
            title="点击选择二维码图片；也支持粘贴截图或拖入图片"
            @click="qrFileInput?.click()"
          >
            <img v-if="qrPreviewUrl" class="qr-preview" :src="qrPreviewUrl" alt="二维码预览" />
            <span class="qr-hint">
              {{ qrDecoding ? "识别中…" : "粘贴 / 拖入 / 点击选择二维码图片" }}
            </span>
          </div>
          <input
            ref="qrFileInput"
            type="file"
            accept="image/*"
            class="qr-file-input"
            @change="onQrFileChange"
          />
        </n-form-item>
        <n-form-item label="密钥">
          <n-input
            v-model:value="form.totp_secret"
            placeholder="Base32 字符串，留空表示不启用 2FA"
          />
        </n-form-item>
        <n-form-item label="算法">
          <n-select
            v-model:value="form.totp_algo"
            :options="[
              { label: '默认 (SHA1)', value: '' },
              { label: 'SHA1', value: 'SHA1' },
              { label: 'SHA256', value: 'SHA256' },
              { label: 'SHA512', value: 'SHA512' },
              { label: 'SM3 (国密扩展，仅 zhmm 互通)', value: 'SM3' },
            ]"
          />
        </n-form-item>
        <n-form-item label="位数">
          <n-input-number v-model:value="form.totp_digits" :min="6" :max="10" />
        </n-form-item>
        <n-form-item label="周期(秒)">
          <n-input-number v-model:value="form.totp_period" :min="1" :max="300" />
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
</template>

<style scoped>
.qr-dropzone {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  min-height: 44px;
  padding: 6px 12px;
  border: 1px dashed var(--app-border-color);
  border-radius: 6px;
  cursor: pointer;
  transition: border-color 0.2s, background-color 0.2s;
}

.qr-dropzone:hover,
.qr-dropzone--over {
  border-color: rgba(64, 152, 252, 0.6);
  border-style: solid;
}

.qr-dropzone--over {
  background-color: rgba(64, 152, 252, 0.08);
}

.qr-preview {
  height: 32px;
  width: 32px;
  border: 1px solid var(--app-border-color);
  border-radius: 4px;
  object-fit: contain;
}

.qr-hint {
  font-size: 13px;
  color: var(--n-text-color-3, #909399);
  user-select: none;
}

.qr-file-input {
  display: none;
}
</style>
