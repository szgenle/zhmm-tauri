<script setup lang="ts">
/**
 * 字段包浮动面板：承载一个装配项（模板 / 数据模组）的普通字段编辑。
 *
 * 定位与层级由父组件决定：父组件按「先右后左、先上后下」算好 left/top 传入，
 * 并在挂载后通过 resize 事件拿到实际高度，用于叠放后续面板。
 * 自身只负责：高度贴内容（超出视口时内容区滚动、头尾钉住）、字段渲染，
 * 以及模板自带 totp 字段时的 TOTP 状态行入口。
 * 字段值不拷贝：values 只读，所有输入经 update:field 交回父组件直接写表单。
 */
import { onBeforeUnmount, onMounted, ref } from "vue";
import type { ObjectDirective } from "vue";
import { zindexable } from "vdirs";
import type { TemplateField } from "../api";
import TemplateFieldInput from "./TemplateFieldInput.vue";

// 与 naive-ui 弹窗共用全局 z-index 计数器：面板在编辑窗口之上、后开的弹窗之下
const vZindexable = zindexable as unknown as ObjectDirective<
  HTMLElement,
  { enabled: boolean }
>;

defineProps<{
  title: string;
  icon: string;
  fields: TemplateField[];
  /** 父组件表单的 custom_fields（只读，用于回显） */
  values: Record<string, string>;
  x: number;
  y: number;
  width: number;
  /** 首次测高定位前隐藏，避免在临时位置闪一下 */
  placed: boolean;
  /** 模板自带 totp 字段时显示的状态行；无则不传 */
  totpRow?: { configured: boolean; summary: string };
}>();

const emit = defineEmits<{
  (e: "close"): void;
  (e: "open-totp"): void;
  (e: "update:field", key: string, v: string): void;
  (e: "resize", h: number): void;
}>();

const root = ref<HTMLElement | null>(null);
let ro: ResizeObserver | null = null;

onMounted(() => {
  const el = root.value;
  if (!el) return;
  emit("resize", el.offsetHeight);
  ro = new ResizeObserver(() => emit("resize", el.offsetHeight));
  ro.observe(el);
});
onBeforeUnmount(() => {
  ro?.disconnect();
  ro = null;
});
</script>

<template>
  <Teleport to="body">
    <div
      ref="root"
      v-zindexable="{ enabled: true }"
      class="pack-panel"
      :style="{
        left: `${x}px`,
        top: `${y}px`,
        width: `${width}px`,
        visibility: placed ? 'visible' : 'hidden',
      }"
    >
      <n-card
        size="small"
        :title="`${icon} ${title}`.trim()"
        closable
        style="box-shadow: var(--app-shadow-lg)"
        content-style="flex: 1 1 auto; min-height: 0; overflow-y: auto"
        @close="emit('close')"
      >
        <n-form label-placement="left" label-width="72">
          <n-form-item v-for="f in fields" :key="f.key" :label="f.label">
            <TemplateFieldInput
              :field="f"
              :value="values[f.key] || ''"
              @update:value="(v: string) => emit('update:field', f.key, v)"
            />
          </n-form-item>
          <n-form-item v-if="totpRow" label="两步验证" :show-feedback="false">
            <div style="display: flex; align-items: center; gap: 10px; width: 100%">
              <n-tag
                v-if="totpRow.configured"
                type="success"
                size="small"
                :bordered="false"
              >
                已配置
              </n-tag>
              <n-tag v-else size="small" :bordered="false">未启用</n-tag>
              <span
                v-if="totpRow.configured"
                style="font-size: 12px; color: var(--n-text-color-3)"
              >
                {{ totpRow.summary }}
              </span>
              <n-button
                size="small"
                secondary
                style="margin-left: auto"
                @click="emit('open-totp')"
              >
                {{ totpRow.configured ? "修改" : "设置" }}
              </n-button>
            </div>
          </n-form-item>
        </n-form>
        <template #footer>
          <n-space justify="end">
            <n-button type="primary" size="small" @click="emit('close')">
              完成
            </n-button>
          </n-space>
        </template>
      </n-card>
    </div>
  </Teleport>
</template>

<style scoped>
.pack-panel {
  position: fixed;
  /* z-index 由 v-zindexable 指令内联写入，与 naive-ui 弹窗共用计数器 */
  max-height: calc(100vh - 32px);
  display: flex;
  flex-direction: column;
}

.pack-panel > :deep(.n-card) {
  flex: 1 1 auto;
  min-height: 0;
}
</style>
