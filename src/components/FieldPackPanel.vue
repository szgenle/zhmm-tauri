<script setup lang="ts">
/**
 * 字段包浮动面板：承载一个装配项（模板 / 数据模组）的普通字段编辑。
 *
 * 定位与层级由父组件决定：父组件按「先右后左、先上后下」算好 left/top 传入，
 * 并在挂载后通过 resize 事件拿到实际高度，用于叠放后续面板。
 * 自身只负责：高度贴内容（超出视口时内容区滚动、头尾钉住）与普通字段渲染；
 * 装配项声明了 totp 字段时，由父组件经 totp 插槽放入 TOTP 配置表单，面板本身不关心 TOTP。
 * actions 插槽：装配项专属动作（如 SSH 密钥的读入 / 导出）钉在底栏左侧，无则底栏只剩「完成」。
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
}>();

const emit = defineEmits<{
  (e: "close"): void;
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
          <!-- totp 字段：父组件决定放什么（TotpConfigForm），与普通字段同处一个 n-form 内保持行距一致 -->
          <slot name="totp" />
        </n-form>
        <template #footer>
          <div class="pack-footer">
            <n-space :size="6" align="center">
              <slot name="actions" />
            </n-space>
            <n-button type="primary" size="small" @click="emit('close')">
              完成
            </n-button>
          </div>
        </template>
      </n-card>
    </div>
  </Teleport>
</template>

<style scoped>
.pack-footer {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 8px;
}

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
  /* 面板会压在列表 / 编辑窗口的文字上：卡片色若带透明度（清透玻璃主题），底下的字会透出来，
     改用 Card 主题自带的 --n-color-modal（实色），与 n-modal 弹窗同一个面子 */
  background-color: var(--n-color-modal);
  /* global.css 给所有 .n-card 的小阴影带 !important，会盖掉内联样式；浮层靠更大的阴影和底下窗口分界 */
  box-shadow: var(--app-shadow-lg) !important;
}
</style>
