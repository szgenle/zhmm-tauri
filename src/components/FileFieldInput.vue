<script setup lang="ts">
/**
 * 文件型字段输入控件：字段值是 base64 JSON（编码见 utils/fileField.ts），界面只显示文件名 + 大小。
 *  - 选择文件：系统对话框选路径 → Rust 读成 base64（大小上限由后端把关）→ 编码进字段
 *  - 导出：选落点 → 重验主密码 → Rust 解码写盘（0600）
 *  - 移除：清空字段值（条目保存后才真正生效）
 * 值不拷贝：props 只读，写入经 update:value 交回父组件。
 */
import { computed, ref } from "vue";
import { useMessage } from "naive-ui";
import { DocumentAttachOutline } from "@vicons/ionicons5";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { api } from "../api";
import { encodeFileValue, formatBytes, parseFileValue } from "../utils/fileField";

const props = defineProps<{ value: string }>();

const emit = defineEmits<{
  (e: "update:value", v: string): void;
}>();

const message = useMessage();
const file = computed(() => parseFileValue(props.value));
const reading = ref(false);
const exporting = ref(false);

async function pick() {
  const picked = await openDialog({
    title: "选择文件",
    multiple: false,
    directory: false,
  });
  if (!picked) return;
  reading.value = true;
  try {
    const fb = await api.readFileB64(picked as string);
    emit("update:value", encodeFileValue(fb));
    message.success(`已读入 ${fb.name}（${formatBytes(fb.size)}）`);
  } catch (e) {
    message.error(`读入失败: ${e}`);
  } finally {
    reading.value = false;
  }
}

function remove() {
  emit("update:value", "");
}

// ===== 导出 =====
const showMaster = ref(false);
const exportPath = ref("");
const masterPassword = ref("");

async function exportFile() {
  const name = file.value?.name || "file";
  let defaultPath = name;
  try {
    defaultPath = await api.defaultHomePath(name);
  } catch {
    // 拿不到家目录就让对话框自己决定默认位置
  }
  const picked = await saveDialog({ title: "保存文件", defaultPath });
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
  const data = file.value?.data;
  if (!data) return;
  exporting.value = true;
  try {
    await api.writeFileB64(exportPath.value, data, masterPassword.value);
    message.success(`已写出 ${exportPath.value}`, { duration: 6000 });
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
  <div class="file-field">
    <template v-if="file">
      <n-tag round size="small" :bordered="false" :title="file.name">
        <template #icon>
          <n-icon :component="DocumentAttachOutline" />
        </template>
        <span class="file-name">{{ file.name }}</span>
        <span class="file-size">{{ formatBytes(file.size) }}</span>
      </n-tag>
      <n-button text size="tiny" :loading="reading" @click="pick">替换</n-button>
      <n-button text size="tiny" :loading="exporting" @click="exportFile">导出</n-button>
      <n-button text size="tiny" type="error" @click="remove">移除</n-button>
    </template>
    <n-button v-else size="small" dashed :loading="reading" @click="pick">
      选择文件…
    </n-button>

    <!-- 导出前重验主密码 -->
    <n-modal
      v-model:show="showMaster"
      preset="card"
      title="确认导出文件（明文）"
      style="width: 460px"
    >
      <n-alert type="warning" style="margin-bottom: 12px">
        文件内容将以明文落盘，权限设为仅本人可读。请重新输入主密码以确认本人操作。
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
  </div>
</template>

<style scoped>
.file-field {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  width: 100%;
}

.file-name {
  display: inline-block;
  max-width: 14em;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  vertical-align: bottom;
}

.file-size {
  margin-left: 6px;
  font-size: 11px;
  opacity: 0.6;
}
</style>
