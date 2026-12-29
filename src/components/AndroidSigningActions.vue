<script setup lang="ts">
/**
 * Android 签名功能项的专属动作条（放在 FieldPackPanel 的 actions 插槽）：
 *  - 解析密钥库：用库口令打开 JKS / PKCS#12 → 读出别名、算证书 SHA-1 / SHA-256 / MD5 指纹并回填
 *  - 新建密钥库：填别名 + 口令 → 后端生成 RSA 2048 自签证书的 PKCS#12 → 文件 / 口令 / 别名 / 指纹一次填入
 *
 * 证书在密钥库里是明文（库口令保护的是私钥与整体校验），所以不需要密钥口令；
 * 库口令为空、或字段里的口令打不开时弹小窗索要，成功与否以后端返回的 status 为准。
 * 多条目时弹选择窗（宽大于高的单列列表）。字段值不拷贝：props 只读，写入经 update:field 交回父组件。
 */
import { computed, reactive, ref } from "vue";
import { useDialog, useMessage } from "naive-ui";
import { api, type AndroidKeystoreEntry } from "../api";
import { ANDROID_FIELDS } from "../utils/builtinModules";
import { encodeFileValue, formatBytes, parseFileValue } from "../utils/fileField";

const props = defineProps<{
  keystoreFile: string;
  keystorePassword: string;
  alias: string;
}>();

const emit = defineEmits<{
  (e: "update:field", key: string, v: string): void;
}>();

const message = useMessage();
const dialog = useDialog();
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

// ===== 新建密钥库 =====
const DEFAULT_VALIDITY_DAYS = 10000;
/** Google Play 对上传 apk 的签名证书要求：至少到这一天 */
const PLAY_MIN_EXPIRY = "2033-10-22";

const showCreate = ref(false);
const creating = ref(false);
const createForm = reactive({
  alias: "",
  password: "",
  common_name: "",
  organization: "",
  organizational_unit: "",
  locality: "",
  state: "",
  country: "",
  validity_days: DEFAULT_VALIDITY_DAYS as number | null,
});
const createError = ref("");

function openCreate() {
  createForm.alias = props.alias.trim();
  createForm.password = "";
  createForm.common_name = "";
  createForm.organization = "";
  createForm.organizational_unit = "";
  createForm.locality = "";
  createForm.state = "";
  createForm.country = "";
  createForm.validity_days = DEFAULT_VALIDITY_DAYS;
  createError.value = "";
  showCreate.value = true;
}

/** 按有效期算出的证书到期日（UTC 日期） */
const notAfter = computed(() => {
  const days = Number(createForm.validity_days);
  if (!days || days <= 0) return "";
  const t = new Date();
  t.setUTCHours(0, 0, 0, 0);
  t.setUTCDate(t.getUTCDate() + days);
  return t.toISOString().slice(0, 10);
});
const expiryTooShort = computed(
  () => notAfter.value !== "" && notAfter.value < PLAY_MIN_EXPIRY,
);
const validityYears = computed(() =>
  Math.round((Number(createForm.validity_days) || 0) / 365),
);

/** 随机口令：去掉 0/O/1/l/I 这些易混字符，16 位够 Android Studio 里手输 */
function randomPassword(len = 16): string {
  const alphabet = "ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnpqrstuvwxyz23456789";
  const buf = new Uint32Array(len);
  crypto.getRandomValues(buf);
  return Array.from(buf, (n) => alphabet[n % alphabet.length]).join("");
}

function handleCreate() {
  const alias = createForm.alias.trim();
  if (!alias) {
    createError.value = "请输入别名（如 release）";
    return;
  }
  if (createForm.password.length < 6) {
    createError.value = "库口令至少 6 位";
    return;
  }
  createError.value = "";
  if (parseFileValue(props.keystoreFile)) {
    dialog.warning({
      title: "替换已有的密钥库文件？",
      content:
        "这个条目已经有一个密钥库文件，新建会把字段里的文件换掉（保存条目后才生效）。原来的文件确定不要了再继续。",
      positiveText: "替换并生成",
      negativeText: "取消",
      onPositiveClick: () => runCreate(),
    });
    return;
  }
  void runCreate();
}

async function runCreate() {
  const alias = createForm.alias.trim();
  const password = createForm.password;
  creating.value = true;
  try {
    const created = await api.createAndroidKeystore({
      alias,
      store_password: password,
      common_name: createForm.common_name,
      organization: createForm.organization,
      organizational_unit: createForm.organizational_unit,
      locality: createForm.locality,
      state: createForm.state,
      country: createForm.country,
      validity_days: Number(createForm.validity_days) || 0,
    });
    const entry: AndroidKeystoreEntry = created.info.entries[0];
    // 文件名跟 Android Studio 的习惯一样用 .jks（内容是 PKCS#12）；别名里的路径字符换掉
    const fileName = `${alias.replace(/[\\/:*?"<>|]/g, "_")}.jks`;
    setField(
      ANDROID_FIELDS.keystoreFile,
      encodeFileValue({ name: fileName, size: created.size, data: created.data_b64 }),
    );
    // PKCS#12 只有一个口令，gradle 的 storePassword / keyPassword 填同一个
    setField(ANDROID_FIELDS.keystorePassword, password);
    setField(ANDROID_FIELDS.keyPassword, password);
    setField(ANDROID_FIELDS.alias, entry.alias);
    setField(ANDROID_FIELDS.sha1, entry.sha1);
    setField(ANDROID_FIELDS.sha256, entry.sha256);
    setField(ANDROID_FIELDS.md5, entry.md5);
    showCreate.value = false;
    message.success(
      `已生成 ${fileName}（${formatBytes(created.size)}），别名 / 口令 / 指纹已填入，记得保存条目`,
      { duration: 6000 },
    );
  } catch (e) {
    message.error(`生成失败: ${e}`);
  } finally {
    creating.value = false;
  }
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
  <!-- 「解析」是开现成文件、「新建」是造新文件（会替换字段里的文件），动作相反，中间垫宽间距免得误点 -->
  <span class="action-gap" aria-hidden="true"></span>
  <n-button
    size="tiny"
    secondary
    type="primary"
    title="不用记 keytool 命令：填别名和口令，直接生成发布签名用的密钥库"
    @click="openCreate"
  >
    新建密钥库
  </n-button>

  <!-- 新建密钥库 -->
  <n-modal
    v-model:show="showCreate"
    preset="card"
    title="新建 Android 签名密钥库"
    style="width: 620px"
    :mask-closable="false"
  >
    <n-alert type="info" :show-icon="false" style="margin-bottom: 12px">
      相当于 keytool -genkeypair：RSA 2048、SHA256withRSA，PKCS#12 格式（与 Android Studio
      新建的 .jks 内容相同）。生成后文件、口令、别名和证书指纹直接填入本条目。
    </n-alert>
    <n-form label-placement="left" label-width="84" :show-feedback="false">
      <div class="grid-2">
        <n-form-item label="别名">
          <n-input
            v-model:value="createForm.alias"
            placeholder="如 release（gradle 的 keyAlias）"
            @keyup.enter="handleCreate"
          />
        </n-form-item>
        <n-form-item label="库口令">
          <n-input-group>
            <n-input
              v-model:value="createForm.password"
              type="password"
              show-password-on="click"
              placeholder="6 位以上"
              @keyup.enter="handleCreate"
            />
            <n-button title="随机生成 16 位" @click="createForm.password = randomPassword()">
              随机
            </n-button>
          </n-input-group>
        </n-form-item>
      </div>
      <n-text v-if="createError" type="error" class="form-error">{{ createError }}</n-text>

      <n-collapse style="margin-top: 8px">
        <n-collapse-item title="高级：证书信息与有效期" name="adv">
          <div class="grid-2">
            <n-form-item label="CN">
              <n-input v-model:value="createForm.common_name" placeholder="默认同别名" />
            </n-form-item>
            <n-form-item label="O 组织">
              <n-input v-model:value="createForm.organization" placeholder="可留空" />
            </n-form-item>
            <n-form-item label="OU 部门">
              <n-input v-model:value="createForm.organizational_unit" placeholder="可留空" />
            </n-form-item>
            <n-form-item label="C 国家">
              <n-input
                v-model:value="createForm.country"
                placeholder="两位代码，如 CN"
                maxlength="2"
              />
            </n-form-item>
            <n-form-item label="L 城市">
              <n-input v-model:value="createForm.locality" placeholder="可留空" />
            </n-form-item>
            <n-form-item label="ST 省 / 州">
              <n-input v-model:value="createForm.state" placeholder="可留空" />
            </n-form-item>
            <n-form-item label="有效期">
              <n-input-number
                v-model:value="createForm.validity_days"
                :min="1"
                :max="36500"
                :step="365"
                style="width: 100%"
              >
                <template #suffix>天</template>
              </n-input-number>
            </n-form-item>
          </div>
          <n-text depth="3" class="form-hint">
            证书到期日 {{ notAfter || "—" }}，约 {{ validityYears }} 年
            <template v-if="expiryTooShort">
              ；<n-text type="error">Google Play 要求签名证书至少到 2033-10-22，请加大有效期</n-text>
            </template>
          </n-text>
        </n-collapse-item>
      </n-collapse>
    </n-form>
    <n-alert type="warning" :show-icon="false" style="margin-top: 12px">
      发布签名密钥库丢了就无法更新 app（国内渠道尤其），请随密码库一起备份；要用时点「导出」还原成
      .jks 文件交给 Android Studio。
    </n-alert>
    <template #footer>
      <n-space justify="end">
        <n-button @click="showCreate = false">取消</n-button>
        <n-button type="primary" :loading="creating" @click="handleCreate">
          生成并填入
        </n-button>
      </n-space>
    </template>
  </n-modal>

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
.action-gap {
  display: inline-block;
  width: 12px;
}

.grid-2 {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 10px 16px;
}

.form-error {
  display: block;
  margin-top: 6px;
  font-size: 12px;
}

.form-hint {
  display: block;
  margin-top: 8px;
  font-size: 12px;
}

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
