<script setup lang="ts">
/**
 * Android 签名功能项的专属动作条（放在 FieldPackPanel 的 actions 插槽）：
 *  - 解析密钥库：用库口令打开 JKS / PKCS#12 → 读出别名、算证书 SHA-1 / SHA-256 / MD5 指纹并回填
 *
 * 证书在密钥库里是明文（库口令保护的是私钥与整体校验），所以不需要密钥口令；
 * 库口令为空、或字段里的口令打不开时弹小窗索要，成功与否以后端返回的 status 为准。
 * 多条目时弹选择窗（宽大于高的单列列表）。字段值不拷贝：props 只读，写入经 update:field 交回父组件。
 */
import { ref } from "vue";
import { useMessage } from "naive-ui";
import { api, type AndroidKeystoreEntry } from "../api";
import { ANDROID_FIELDS } from "../utils/builtinModules";
import { parseFileValue } from "../utils/fileField";

const props = defineProps<{
  keystoreFile: string;
  keystorePassword: string;
  alias: string;
}>();

const emit = defineEmits<{
  (e: "update:field", key: string, v: string): void;
}>();

const message = useMessage();
const parsing = ref(false);

function setField(key: string, v: string) {
  emit("update:field", key, v);
}

// ===== 库口令小窗 =====
const showPassword = ref(false);
const passwordInput = ref("");
const passwordError = ref("");

function openPasswordModal(error = "") {
  passwordInput.value = "";
  passwordError.value = error;
  showPassword.value = true;
}

// ===== 多条目选择窗 =====
const showPicker = ref(false);
const pickerList = ref<AndroidKeystoreEntry[]>([]);
/** 本次解析用的库口令：选定条目时一并写回库口令字段 */
let parsedPassword = "";

function handleEntries(entries: AndroidKeystoreEntry[], password: string) {
  parsedPassword = password;
  const want = props.alias.trim().toLowerCase();
  const match = want ? entries.find((e) => e.alias.toLowerCase() === want) : undefined;
  if (match) {
    fill(match);
  } else if (entries.length === 1) {
    fill(entries[0]);
  } else {
    pickerList.value = entries;
    showPicker.value = true;
  }
}

function fill(entry: AndroidKeystoreEntry) {
  setField(ANDROID_FIELDS.keystorePassword, parsedPassword);
  setField(ANDROID_FIELDS.alias, entry.alias);
  setField(ANDROID_FIELDS.sha1, entry.sha1);
  setField(ANDROID_FIELDS.sha256, entry.sha256);
  setField(ANDROID_FIELDS.md5, entry.md5);
  showPicker.value = false;
  message.success(`已解析：别名 ${entry.alias}，SHA-1 / SHA-256 / MD5 已填入`);
}

/** 「解析密钥库」：库口令字段有值就直接用，否则先要口令 */
async function handleParse() {
  if (!parseFileValue(props.keystoreFile)) {
    message.warning("请先选择密钥库文件");
    return;
  }
  const pw = props.keystorePassword.trim();
  if (!pw) {
    openPasswordModal();
    return;
  }
  await parseWith(pw);
}

async function parseWith(password: string) {
  const file = parseFileValue(props.keystoreFile);
  if (!file) return;
  parsing.value = true;
  try {
    const info = await api.parseAndroidKeystore(file.data, password);
    if (info.status === "ok") {
      showPassword.value = false;
      passwordInput.value = "";
      passwordError.value = "";
      if (!info.entries.length) {
        // 口令是对的，照样写回，免得白输
        setField(ANDROID_FIELDS.keystorePassword, password);
        message.warning("密钥库里没有带证书的条目，算不出指纹");
        return;
      }
      handleEntries(info.entries, password);
    } else if (info.status === "wrong_password") {
      const err = `${info.format || "密钥库"} 口令不对，打不开这个密钥库`;
      if (showPassword.value) {
        passwordInput.value = "";
        passwordError.value = err;
      } else {
        openPasswordModal(err);
      }
    } else {
      message.warning("格式未识别：不是 JKS / PKCS#12 密钥库，或文件已损坏");
    }
  } catch (e) {
    message.error(`解析失败: ${e}`);
  } finally {
    parsing.value = false;
  }
}

function confirmPassword() {
  if (!passwordInput.value) {
    passwordError.value = "请输入库口令";
    return;
  }
  parseWith(passwordInput.value);
}
</script>

<template>
  <n-button
    size="tiny"
    secondary
    :loading="parsing"
    title="用库口令打开密钥库，读出别名与证书指纹"
    @click="handleParse"
  >
    解析密钥库
  </n-button>

  <!-- 库口令小窗 -->
  <n-modal
    v-model:show="showPassword"
    preset="card"
    title="密钥库口令"
    style="width: 420px"
    :mask-closable="false"
  >
    <n-alert type="info" :show-icon="false" style="margin-bottom: 12px">
      输入密钥库口令（storePassword）才能打开它、读出别名与证书指纹；口令会一并填入「库口令」。
    </n-alert>
    <n-input
      v-model:value="passwordInput"
      type="password"
      show-password-on="click"
      autofocus
      :status="passwordError ? 'error' : undefined"
      :placeholder="passwordError || '库口令'"
      @keyup.enter="confirmPassword"
    />
    <template #footer>
      <n-space justify="end">
        <n-button @click="showPassword = false">取消</n-button>
        <n-button type="primary" :loading="parsing" @click="confirmPassword">
          解析
        </n-button>
      </n-space>
    </template>
  </n-modal>

  <!-- 多条目选择窗 -->
  <n-modal
    v-model:show="showPicker"
    preset="card"
    title="选择要用的条目"
    style="width: 480px"
  >
    <n-alert type="info" :show-icon="false" style="margin-bottom: 12px">
      这个密钥库有 {{ pickerList.length }} 个条目，点一个作为别名与指纹填入。
    </n-alert>
    <div class="pick-list">
      <button
        v-for="e in pickerList"
        :key="e.alias"
        type="button"
        class="pick-item"
        @click="fill(e)"
      >
        <span class="pick-head">
          <span class="pick-alias">{{ e.alias }}</span>
          <n-tag
            size="small"
            round
            :bordered="false"
            :type="e.kind === 'private_key' ? 'success' : 'default'"
          >
            {{ e.kind === "private_key" ? "私钥条目" : "仅证书" }}
          </n-tag>
        </span>
        <span class="pick-fp">SHA-1 {{ e.sha1 }}</span>
      </button>
    </div>
  </n-modal>
</template>

<style scoped>
.pick-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.pick-item {
  display: flex;
  flex-direction: column;
  gap: 4px;
  width: 100%;
  padding: 8px 10px;
  border: 1px solid var(--app-border-color);
  border-radius: 6px;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
  transition:
    border-color 0.15s,
    background-color 0.15s;
}

.pick-item:hover {
  background: var(--n-color-hover, rgba(0, 0, 0, 0.04));
}

.pick-head {
  display: flex;
  align-items: center;
  gap: 8px;
}

.pick-alias {
  font-weight: 600;
}

.pick-fp {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 11px;
  opacity: 0.7;
  word-break: break-all;
}
</style>
