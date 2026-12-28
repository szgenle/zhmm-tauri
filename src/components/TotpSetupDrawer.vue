<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import { useMessage } from "naive-ui";
import { api } from "../api";
import { decodeQrImage } from "../utils/qrDecode";
import { handleDragRegionMouseDown } from "../utils/windowDrag";

interface TotpConfig {
  secret: string;
  algo: string;
  digits: number;
  period: number;
}

const props = defineProps<{
  show: boolean;
  initial?: TotpConfig | null;
}>();

const emit = defineEmits<{
  (e: "update:show", v: boolean): void;
  (e: "confirm", v: TotpConfig): void;
  // otpauth 导入时服务方携带的账号名，由父组件决定是否回填表单账号
  (e: "suggest-user-id", v: string): void;
}>();

const message = useMessage();

// 抽屉内本地副本：点「确定」才写回父表单，取消则丢弃
const local = reactive<TotpConfig>({
  secret: "",
  algo: "",
  digits: 6,
  period: 30,
});
const otpauthUri = ref("");

const hasExisting = computed(() => !!props.initial?.secret);

watch(
  () => props.show,
  (visible) => {
    if (!visible) {
      clearQrPreview();
      qrDragOver.value = false;
      return;
    }
    const init = props.initial;
    local.secret = init?.secret || "";
    local.algo = init?.algo || "";
    local.digits = init?.digits || 6;
    local.period = init?.period || 30;
    otpauthUri.value = "";
  }
);

function handleConfirm() {
  emit("confirm", { ...local });
  emit("update:show", false);
}

function handleClear() {
  emit("confirm", { secret: "", algo: "", digits: 6, period: 30 });
  emit("update:show", false);
  message.success("已清除两步验证配置");
}

async function importOtpauth() {
  if (!otpauthUri.value.trim()) {
    message.error("请粘贴 otpauth:// URI");
    return;
  }
  try {
    const p = await api.parseOtpauth(otpauthUri.value.trim());
    local.secret = p.secret;
    local.algo = p.algo;
    local.digits = p.digits;
    local.period = p.period;
    if (p.label || p.issuer) {
      emit("suggest-user-id", p.label || p.issuer);
    }
    otpauthUri.value = "";
    message.success("已导入 TOTP 配置");
  } catch (e: any) {
    message.error(`解析失败: ${e}`);
  }
}

// ===== 二维码图片识别：图片 → jsQR 解码 → 按内容形态分发 =====

// 粘贴 / 拖拽 / 选图三个入口共用
const qrDecoding = ref(false);
const qrDragOver = ref(false);
const qrPreviewUrl = ref("");
const qrFileInput = ref<HTMLInputElement | null>(null);
let qrPreviewObjectUrl = "";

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

function onDocumentPaste(e: ClipboardEvent) {
  if (!props.show || qrDecoding.value) return;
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
  if (!props.show) return;
  if (e.dataTransfer && Array.from(e.dataTransfer.types).includes("Files")) {
    e.preventDefault();
    qrDragOver.value = true;
  }
}

function onDocumentDragLeave() {
  qrDragOver.value = false;
}

function onDocumentDrop(e: DragEvent) {
  if (!props.show) return;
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
    local.secret = t;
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
</script>

<template>
  <n-drawer
    :show="show"
    :width="380"
    placement="right"
    :mask-closable="false"
    @update:show="emit('update:show', $event)"
  >
    <n-drawer-content closable>
      <template #header>
        <div style="user-select: none" @mousedown="handleDragRegionMouseDown">两步验证 (TOTP)</div>
      </template>
      <n-form label-placement="left" label-width="72">
        <n-form-item label="二维码">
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
        <n-form-item label="otpauth">
          <n-input-group>
            <n-input
              v-model:value="otpauthUri"
              placeholder="粘贴 otpauth://totp/... 一键导入"
              style="flex: 1"
            />
            <n-button @click="importOtpauth">导入</n-button>
          </n-input-group>
        </n-form-item>
        <n-form-item label="密钥">
          <n-input v-model:value="local.secret" placeholder="Base32 字符串" />
        </n-form-item>
        <n-form-item label="算法">
          <n-select
            v-model:value="local.algo"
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
          <n-input-number v-model:value="local.digits" :min="6" :max="10" style="width: 130px" />
        </n-form-item>
        <n-form-item label="周期(秒)">
          <n-input-number v-model:value="local.period" :min="1" :max="300" style="width: 130px" />
        </n-form-item>
      </n-form>
      <template #footer>
        <div style="display: flex; align-items: center; justify-content: space-between; width: 100%">
          <n-button v-if="hasExisting" size="small" quaternary type="error" @click="handleClear">
            清除配置
          </n-button>
          <n-space>
            <n-button @click="emit('update:show', false)">取消</n-button>
            <n-button type="primary" @click="handleConfirm">确定</n-button>
          </n-space>
        </div>
      </template>
    </n-drawer-content>
  </n-drawer>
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
