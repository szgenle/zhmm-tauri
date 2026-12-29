<script setup lang="ts">
/**
 * SSH 密钥功能项的专属动作条（放在 FieldPackPanel 的 actions 插槽，钉在面板底栏左侧）：
 *  - 从文件读入：选私钥文件 → 私钥字段填原文 → 自动解析公钥 / 指纹 / 算法
 *  - 解析：对当前私钥字段内容重新解析（手动粘贴后用）
 *  - 导出密钥文件：选私钥落点 → 重验主密码 → 后端写出 私钥(0600) + 同名 .pub
 *
 * 带口令的私钥弹小窗要口令，解开后口令顺手填进口令字段（用户正是来存这个的）；
 * 格式认不出只存原文、其余字段手填，不阻塞。字段值不拷贝：props 只读，写入经 update:field 交回父组件。
 */
import { ref } from "vue";
import { useMessage } from "naive-ui";
import { save as saveDialog, open as openDialog } from "@tauri-apps/plugin-dialog";
import { api, type SshKeyInfo } from "../api";
import { SSH_FIELDS } from "../utils/builtinModules";

const props = defineProps<{
  privateKey: string;
  publicKey: string;
  passphrase: string;
  /** 算法字段，只用来猜导出时的默认文件名 */
  algorithm: string;
}>();

const emit = defineEmits<{
  (e: "update:field", key: string, v: string): void;
}>();

const message = useMessage();
const parsing = ref(false);
const exporting = ref(false);

function setField(key: string, v: string) {
  emit("update:field", key, v);
}

// ===== 口令小窗 =====
const showPassphrase = ref(false);
const passphraseInput = ref("");
const passphraseError = ref("");
/** 小窗确认后要重试的私钥原文：props 要到下一次渲染才跟上，先自己拿着 */
let pendingKey = "";

function openPassphraseModal(error = "") {
  passphraseInput.value = "";
  passphraseError.value = error;
  showPassphrase.value = true;
}

/** 解析结果的统一落地；`fillPassphrase` 仅在经口令小窗解密成功时传入 */
function applyInfo(info: SshKeyInfo, keyText: string, fillPassphrase?: string) {
  switch (info.status) {
    case "ok":
      setField(SSH_FIELDS.publicKey, info.public_key);
      setField(SSH_FIELDS.fingerprint, info.fingerprint);
      setField(SSH_FIELDS.algorithm, info.algorithm);
      if (fillPassphrase) setField(SSH_FIELDS.passphrase, fillPassphrase);
      message.success(`已解析：${info.algorithm || "未知算法"}，公钥 / 指纹 / 算法已填入`);
      break;
    case "need_passphrase":
      pendingKey = keyText;
      openPassphraseModal();
      break;
    case "wrong_passphrase":
      pendingKey = keyText;
      openPassphraseModal("口令不对，解不开这把私钥");
      break;
    default:
      message.warning("格式未识别：已存入私钥原文，公钥 / 指纹 / 算法请手动填写");
  }
}

async function parseKey(keyText: string, passphrase: string | null) {
  if (!keyText.trim()) {
    message.warning("请先填写私钥");
    return;
  }
  parsing.value = true;
  try {
    const info = await api.parseSshKey(keyText, passphrase);
    applyInfo(info, keyText);
  } catch (e) {
    message.error(`解析失败: ${e}`);
  } finally {
    parsing.value = false;
  }
}

/** 「解析」：对私钥字段当前内容解析；口令字段有值就带上 */
function parseCurrent() {
  parseKey(props.privateKey, props.passphrase.trim() || null);
}

async function confirmPassphrase() {
  if (!passphraseInput.value) {
    passphraseError.value = "请输入口令";
    return;
  }
  parsing.value = true;
  try {
    const info = await api.parseSshKey(pendingKey, passphraseInput.value);
    if (info.status === "ok") {
      showPassphrase.value = false;
      applyInfo(info, pendingKey, passphraseInput.value);
      passphraseInput.value = "";
    } else if (info.status === "wrong_passphrase") {
      passphraseInput.value = "";
      passphraseError.value = "口令不对，解不开这把私钥";
    } else {
      // 走到这里说明私钥原文不是加密格式了（理论上不会发生），按未识别处理
      showPassphrase.value = false;
      applyInfo(info, pendingKey);
    }
  } catch (e) {
    message.error(`解析失败: ${e}`);
  } finally {
    parsing.value = false;
  }
}

function skipPassphrase() {
  showPassphrase.value = false;
  passphraseInput.value = "";
  message.info("已存入私钥原文；公钥 / 指纹未解析，可稍后点「解析」补齐");
}

// ===== 从文件读入 =====
async function handleImport() {
  const picked = await openDialog({
    title: "选择 SSH 私钥文件",
    multiple: false,
    directory: false,
  });
  if (!picked) return;
  parsing.value = true;
  try {
    const text = await api.readSshKeyFile(picked as string);
    // 选错文件的两个常见情形：拿成了 .pub / PuTTY 的 .ppk
    if (/^(ssh-(rsa|ed25519|dss)|ecdsa-sha2-\S+|sk-\S+)\s+\S+/.test(text)) {
      setField(SSH_FIELDS.publicKey, text);
      message.info("这是公钥文件，已填入公钥；私钥请选同目录下不带扩展名的那个");
      return;
    }
    if (text.startsWith("PuTTY-User-Key-File-")) {
      message.warning("PuTTY .ppk 格式暂不支持，请先用 PuTTYgen 导出为 OpenSSH 格式再读入");
      return;
    }
    setField(SSH_FIELDS.privateKey, text);
    await parseKey(text, null);
  } catch (e) {
    message.error(`读入失败: ${e}`);
  } finally {
    parsing.value = false;
  }
}

// ===== 导出密钥文件 =====
const showMaster = ref(false);
const exportPath = ref("");
const masterPassword = ref("");

/** 按 ssh-keygen 的习惯起默认名：id_ed25519 / id_rsa / id_ecdsa */
function fileNameFor(algorithm: string): string {
  const a = algorithm.toUpperCase();
  if (a.includes("ED25519")) return "id_ed25519";
  if (a.includes("RSA")) return "id_rsa";
  if (a.includes("ECDSA")) return "id_ecdsa";
  return "id_ssh";
}

async function handleExport() {
  if (!props.privateKey.trim()) {
    message.warning("私钥为空，没有可导出的内容");
    return;
  }
  let defaultPath = fileNameFor(props.algorithm);
  try {
    defaultPath = await api.defaultSshPath(defaultPath);
  } catch {
    // 拿不到家目录就让对话框自己决定默认位置
  }
  const picked = await saveDialog({
    title: "保存私钥文件（公钥写到同名的 .pub）",
    defaultPath,
  });
  if (!picked) return;
  exportPath.value = picked as string;
  masterPassword.value = "";
  showMaster.value = true;
}

async function confirmExport() {
  if (!masterPassword.value) {
    message.error("请输入主密码");
    return;
  }
  exporting.value = true;
  try {
    const files = await api.exportSshKey(
      exportPath.value,
      props.privateKey,
      props.publicKey,
      props.passphrase.trim() || null,
      masterPassword.value,
    );
    message.success(`已写出 ${files.private_path} 与 ${files.public_path}`, {
      duration: 6000,
    });
    showMaster.value = false;
    masterPassword.value = "";
  } catch (e) {
    message.error(`导出失败: ${e}`);
  } finally {
    exporting.value = false;
  }
}
</script>

<template>
  <n-button size="tiny" secondary :loading="parsing" @click="handleImport">
    从文件读入
  </n-button>
  <n-button
    size="tiny"
    quaternary
    :disabled="!privateKey.trim()"
    title="按当前私钥内容重新填公钥 / 指纹 / 算法"
    @click="parseCurrent"
  >
    解析
  </n-button>
  <n-button
    size="tiny"
    secondary
    :disabled="!privateKey.trim()"
    :loading="exporting"
    title="还原为私钥文件 + 同名 .pub"
    @click="handleExport"
  >
    导出密钥文件
  </n-button>

  <!-- 口令小窗 -->
  <n-modal
    v-model:show="showPassphrase"
    preset="card"
    title="私钥口令"
    style="width: 420px"
    :mask-closable="false"
  >
    <n-alert type="info" :show-icon="false" style="margin-bottom: 12px">
      这把私钥带口令保护，输入口令才能解出公钥和指纹；口令会一并填进口令字段。
    </n-alert>
    <n-input
      v-model:value="passphraseInput"
      type="password"
      show-password-on="click"
      autofocus
      :status="passphraseError ? 'error' : undefined"
      :placeholder="passphraseError || '私钥口令'"
      @keyup.enter="confirmPassphrase"
    />
    <template #footer>
      <n-space justify="end">
        <n-button @click="skipPassphrase">跳过</n-button>
        <n-button type="primary" :loading="parsing" @click="confirmPassphrase">
          解密
        </n-button>
      </n-space>
    </template>
  </n-modal>

  <!-- 导出前重验主密码 -->
  <n-modal
    v-model:show="showMaster"
    preset="card"
    title="确认导出密钥文件（明文）"
    style="width: 460px"
  >
    <n-alert type="warning" style="margin-bottom: 12px">
      私钥将以明文落盘，文件权限设为仅本人可读。请重新输入主密码以确认本人操作。
    </n-alert>
    <n-form>
      <n-form-item label="文件">
        <n-text style="word-break: break-all">{{ exportPath }}</n-text>
      </n-form-item>
      <n-form-item label="主密码">
        <n-input
          v-model:value="masterPassword"
          type="password"
          show-password-on="click"
          placeholder="请输入当前主密码"
          @keyup.enter="confirmExport"
        />
      </n-form-item>
    </n-form>
    <template #footer>
      <n-space justify="end">
        <n-button @click="showMaster = false">取消</n-button>
        <n-button type="primary" :loading="exporting" @click="confirmExport">
          导出
        </n-button>
      </n-space>
    </template>
  </n-modal>
</template>
