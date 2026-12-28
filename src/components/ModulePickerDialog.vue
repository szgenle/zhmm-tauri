<script setup lang="ts">
import { computed, ref, watch } from "vue";
import type { FieldModule } from "../utils/builtinModules";
import { handleDragRegionMouseDown } from "../utils/windowDrag";

const props = defineProps<{
  show: boolean;
  /** 可装配的模组清单 */
  modules: FieldModule[];
  /** 当前已装配的模组 id */
  selected: string[];
  /** 已填写数据的模组 id（弹窗内标记「已填」） */
  filled: string[];
}>();

const emit = defineEmits<{
  (e: "update:show", v: boolean): void;
  /** 点「确定」时回传完整勾选结果，装配/卸载的 diff 与数据清除由父组件处理 */
  (e: "confirm", ids: string[]): void;
}>();

// 弹窗内本地副本：点「确定」才生效，关闭则丢弃
const local = ref<string[]>([]);

const filledSet = computed(() => new Set(props.filled));
const localSet = computed(() => new Set(local.value));

watch(
  () => props.show,
  (visible) => {
    if (visible) local.value = [...props.selected];
  }
);

function toggle(id: string) {
  const idx = local.value.indexOf(id);
  if (idx >= 0) {
    local.value.splice(idx, 1);
  } else {
    local.value.push(id);
  }
}

function handleConfirm() {
  emit("confirm", [...local.value]);
  emit("update:show", false);
}
</script>

<template>
  <n-modal
    :show="show"
    preset="card"
    style="width: 460px"
    @update:show="emit('update:show', $event)"
  >
    <template #header>
      <div style="user-select: none" @mousedown="handleDragRegionMouseDown">装配数据模组</div>
    </template>
    <div class="module-list">
      <div
        v-for="m in modules"
        :key="m.id"
        class="module-row"
        :class="{ selected: localSet.has(m.id) }"
        @click="toggle(m.id)"
      >
        <n-checkbox
          :checked="localSet.has(m.id)"
          @update:checked="toggle(m.id)"
          @click.stop
        />
        <span class="module-icon">{{ m.icon }}</span>
        <div class="module-meta">
          <div class="module-name">
            {{ m.name }}
            <n-tag
              v-if="filledSet.has(m.id)"
              size="tiny"
              :bordered="false"
              type="success"
            >
              已填
            </n-tag>
          </div>
          <div class="module-desc">{{ m.description }}</div>
        </div>
      </div>
    </div>
    <template #footer>
      <n-space justify="end">
        <n-button @click="emit('update:show', false)">取消</n-button>
        <n-button type="primary" @click="handleConfirm">确定</n-button>
      </n-space>
    </template>
  </n-modal>
</template>

<style scoped>
.module-list {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.module-row {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 9px 12px;
  border: 1px solid var(--app-border-color);
  border-radius: 6px;
  cursor: pointer;
  transition: border-color 0.15s, background-color 0.15s;
}

.module-row:hover {
  background: var(--n-color-hover, rgba(0, 0, 0, 0.04));
}

.module-row.selected {
  border-color: rgba(64, 152, 252, 0.5);
  background: rgba(64, 152, 252, 0.06);
}

.module-icon {
  font-size: 18px;
  line-height: 1.4;
}

.module-meta {
  flex: 1;
  min-width: 0;
}

.module-name {
  font-size: 13px;
  font-weight: 500;
  display: flex;
  align-items: center;
  gap: 6px;
}

.module-desc {
  font-size: 12px;
  color: var(--n-text-color-3, #909399);
  margin-top: 2px;
}
</style>
