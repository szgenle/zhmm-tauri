<script setup lang="ts">
/**
 * 筛选管理面板（「标签管理」页的筛选板块）
 *
 * 左列：预设大厂分组，关键字只读展示 + 显隐开关；
 * 右列：用户自定义筛选规则，新建 / 编辑 / 删除。
 * 侧栏 TagSidebar 只负责展示与切换，增删改都集中在这里。
 */
import { computed, ref } from "vue";
import { useDialog } from "naive-ui";
import { AddOutline, CreateOutline, TrashOutline } from "@vicons/ionicons5";
import {
  useCustomTagRules,
  PRESET_RULES,
  type CustomTagRule,
} from "../composables/useCustomTagRules";

const dialog = useDialog();
const { rules, addRule, updateRule, removeRule, isPresetEnabled, setPresetEnabled } =
  useCustomTagRules();

// ========== 自定义规则 编辑 / 新建 弹窗 ==========
const showEditDialog = ref(false);
const editingId = ref<string | null>(null); // null = 新建
const editName = ref("");
const editKeywords = ref<string[]>([]);

function openCreate() {
  editingId.value = null;
  editName.value = "";
  editKeywords.value = [];
  showEditDialog.value = true;
}

function openEdit(rule: CustomTagRule) {
  editingId.value = rule.id;
  editName.value = rule.name;
  editKeywords.value = [...rule.keywords];
  showEditDialog.value = true;
}

const canSaveEdit = computed(() => {
  return editName.value.trim().length > 0 && editKeywords.value.some((k) => k.trim());
});

function saveEdit() {
  if (!canSaveEdit.value) return;
  if (editingId.value) {
    updateRule(editingId.value, {
      name: editName.value,
      keywords: editKeywords.value,
    });
  } else {
    addRule(editName.value, editKeywords.value);
  }
  showEditDialog.value = false;
}

function confirmDelete(rule: CustomTagRule) {
  dialog.warning({
    title: "删除自定义筛选",
    content: `确定要删除自定义筛选「${rule.name}」吗？`,
    positiveText: "删除",
    negativeText: "取消",
    // 选中态的清理由 TagSidebar 的失效 sentinel watch 自动完成
    onPositiveClick: () => removeRule(rule.id),
  });
}
</script>

<template>
  <div class="filter-panel">
    <!-- 左：预设筛选（关键字只读 + 显隐开关） -->
    <div class="panel-col">
      <div class="col-header">
        <span class="col-title">预设筛选</span>
        <n-text depth="3" style="font-size: 11px">关闭后不在侧栏显示，随时可重新打开</n-text>
      </div>
      <div class="col-body">
        <div v-for="rule in PRESET_RULES" :key="rule.id" class="rule-row preset-row">
          <div class="rule-head">
            <span class="rule-name">{{ rule.name }}</span>
            <n-switch
              size="small"
              :value="isPresetEnabled(rule.id)"
              @update:value="(v: boolean) => setPresetEnabled(rule.id, v)"
            />
          </div>
          <div class="rule-keywords">
            <n-tag v-for="k in rule.keywords" :key="k" size="tiny" :bordered="false">{{ k }}</n-tag>
          </div>
        </div>
      </div>
    </div>

    <!-- 右：自定义筛选 -->
    <div class="panel-col">
      <div class="col-header">
        <span class="col-title">自定义筛选</span>
        <n-button size="tiny" @click="openCreate">
          <template #icon><n-icon :component="AddOutline" /></template>
          新建
        </n-button>
      </div>
      <div class="col-body">
        <div v-if="rules.length === 0" class="custom-empty">
          还没有自定义筛选。点「新建」，用关键字（如 <code>icbc.com</code>）把一类网址归成一组。
        </div>
        <div v-for="rule in rules" :key="rule.id" class="rule-row custom-row">
          <div class="rule-head">
            <span class="rule-name">{{ rule.name }}</span>
            <span class="row-actions">
              <n-button text size="tiny" title="编辑" @click="openEdit(rule)">
                <template #icon><n-icon :component="CreateOutline" /></template>
              </n-button>
              <n-button text size="tiny" title="删除" @click="confirmDelete(rule)">
                <template #icon><n-icon :component="TrashOutline" /></template>
              </n-button>
            </span>
          </div>
          <div class="rule-keywords">
            <n-tag v-for="k in rule.keywords" :key="k" size="tiny" :bordered="false">{{ k }}</n-tag>
            <n-text v-if="rule.keywords.length === 0" depth="3" style="font-size: 11px">
              （无关键字）
            </n-text>
          </div>
        </div>
      </div>
    </div>

    <!-- 自定义筛选 编辑 / 新建 弹窗 -->
    <n-modal
      v-model:show="showEditDialog"
      preset="card"
      :title="editingId ? '编辑自定义筛选' : '新建自定义筛选'"
      style="width: 440px"
      :mask-closable="false"
    >
      <n-form-item label="名称" :show-feedback="false" style="margin-bottom: 12px">
        <n-input v-model:value="editName" placeholder="如：工作邮箱" maxlength="20" show-count />
      </n-form-item>
      <n-form-item label="关键字" :show-feedback="false">
        <div style="width: 100%">
          <n-dynamic-tags v-model:value="editKeywords" />
          <div class="hint-text">
            匹配条目的<strong>网址 / 域名</strong>，任一关键字命中即算入此筛选；
            不区分大小写，可填如 <code>icbc.com</code>、<code>github</code>。
          </div>
        </div>
      </n-form-item>
      <template #footer>
        <n-space justify="end">
          <n-button @click="showEditDialog = false">取消</n-button>
          <n-button type="primary" :disabled="!canSaveEdit" @click="saveEdit">
            保存
          </n-button>
        </n-space>
      </template>
    </n-modal>
  </div>
</template>

<style scoped>
.filter-panel {
  flex: 1 1 auto;
  min-height: 0;
  display: flex;
  gap: 12px;
}

.panel-col {
  flex: 1 1 0;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  border: 1px solid var(--app-border-color);
  border-radius: 8px;
  background: var(--app-card-bg);
  overflow: hidden;
}

.col-header {
  flex: none;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 8px 12px;
  border-bottom: 1px solid var(--app-border-color);
}

.col-title {
  font-size: 13px;
  font-weight: 600;
}

.col-body {
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
  padding: 8px 10px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.rule-row {
  border: 1px solid var(--app-border-color);
  border-radius: 6px;
  padding: 8px 10px;
}

/* 预设行底色略淡，与自定义区分 */
.preset-row {
  background: var(--app-hover-bg, rgba(0, 0, 0, 0.015));
}

.rule-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.rule-name {
  font-size: 13px;
  font-weight: 500;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.row-actions {
  flex: none;
  display: inline-flex;
  align-items: center;
  gap: 2px;
  opacity: 0.55;
  transition: opacity 0.15s ease;
}

.rule-row:hover .row-actions {
  opacity: 1;
}

.rule-keywords {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  margin-top: 6px;
}

.custom-empty {
  font-size: 12px;
  color: var(--n-text-color-3, #999);
  padding: 10px 4px;
  line-height: 1.6;
}

.custom-empty code,
.hint-text code {
  background: var(--n-action-color, rgba(0, 0, 0, 0.05));
  padding: 1px 4px;
  border-radius: 3px;
  font-size: 11px;
}

.hint-text {
  margin-top: 6px;
  font-size: 12px;
  color: var(--n-text-color-3, #888);
  line-height: 1.5;
}

/* 深色主题适配 */
:global(html[data-theme="dark"] .preset-row) {
  background: rgba(255, 255, 255, 0.03);
}
</style>
