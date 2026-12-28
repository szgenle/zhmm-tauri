<script setup lang="ts">
/**
 * 模板/模组字段输入控件：按 field_type 分发渲染（multiline/secret/普通文本）。
 * 模板业务字段与数据模组字段共用，保证两处渲染行为一致。
 * totp 类型不在此渲染（由 TOTP 配置区统一承载，数据落条目 totp_* 字段）。
 */
import type { TemplateField } from "../api";

defineProps<{
  field: TemplateField;
  value: string;
}>();

const emit = defineEmits<{
  (e: "update:value", v: string): void;
}>();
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
