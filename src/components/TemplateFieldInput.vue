<script setup lang="ts">
/**
 * 模板/模组字段输入控件：按 field_type 分发渲染（multiline/multiline_secret/secret/file/普通文本）。
 * 模板业务字段与数据模组字段共用，保证两处渲染行为一致。
 * totp 类型不在此渲染（由 TOTP 配置区统一承载，数据落条目 totp_* 字段）；
 * file 类型交给 FileFieldInput（二进制以 base64 存在字段字符串里，只显示文件名 / 大小）。
 */
import { ref } from "vue";
import type { TemplateField } from "../api";
import FileFieldInput from "./FileFieldInput.vue";

defineProps<{
  field: TemplateField;
  value: string;
}>();

const emit = defineEmits<{
  (e: "update:value", v: string): void;
}>();

/** 多行密文的临时明文开关：默认遮蔽，点「显示」才露出来；面板关闭即卸载复位 */
const revealed = ref(false);
</script>

<template>
  <n-input
    v-if="field.field_type === 'multiline'"
    :value="value"
    type="textarea"
    :rows="3"
    :placeholder="field.placeholder"
    @update:value="emit('update:value', $event)"
  />
  <!-- 多行密文：textarea 没有 password 模式，用 -webkit-text-security 把字符画成圆点（换行保留，行数可见内容不可读） -->
  <div v-else-if="field.field_type === 'multiline_secret'" class="ms-row">
    <n-input
      :value="value"
      type="textarea"
      :autosize="{ minRows: 6, maxRows: 14 }"
      :class="{ 'ms-masked': !revealed }"
      :placeholder="field.placeholder"
      @update:value="emit('update:value', $event)"
    />
    <n-button text size="tiny" class="ms-toggle" @click="revealed = !revealed">
      {{ revealed ? "隐藏" : "显示" }}
    </n-button>
  </div>
  <!-- 文件型：值是 base64 JSON，控件只显示文件名 / 大小并自带读入 / 导出 -->
  <FileFieldInput
    v-else-if="field.field_type === 'file'"
    :value="value"
    @update:value="emit('update:value', $event)"
  />
  <n-input
    v-else-if="field.field_type === 'secret'"
    :value="value"
    type="password"
    show-password-on="click"
    :placeholder="field.placeholder"
    @update:value="emit('update:value', $event)"
  />
  <n-input
    v-else
    :value="value"
    :placeholder="field.placeholder"
    @update:value="emit('update:value', $event)"
  />
</template>

<style scoped>
.ms-row {
  display: grid;
  grid-template-columns: 1fr auto;
  gap: 6px;
  align-items: start;
  width: 100%;
}

.ms-masked :deep(textarea) {
  -webkit-text-security: disc !important;
}

.ms-toggle {
  margin-top: 4px;
}
</style>
