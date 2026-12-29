<script setup lang="ts">
/**
 * 装配弹窗：把「模板」与「数据模组」统一为可装配的字段包。
 *  - 模板：来自库内 AccountTemplate，单选互斥（一个账号一种类型，落条目 template_id）
 *  - 模组：预置 FieldModule，多选（装配状态不落盘，由数据反推）
 * 自动识别命中的推荐模板置顶并标注原因；装配/卸载的 diff 与数据清除由父组件处理。
 * UI 分组名用用户语言：模板组显示「类型（选一个）」，模组组显示「功能（可多选）」。
 * 两栏内部再分段，段间画带小字的分割线：左栏模组按 group 切段（通用/开发者），
 * 右栏模板按来源归类（内建→生活、社区包装入→包名、其余→自建，见 communityTemplates）。
 */
import { computed, ref, watch } from "vue";
import type { AccountTemplate } from "../api";
import { MODULE_GROUP_LABELS } from "../utils/builtinModules";
import type { FieldModule } from "../utils/builtinModules";
import { groupTemplatesByCategory } from "../utils/communityTemplates";
import { handleDragRegionMouseDown } from "../utils/windowDrag";

const props = defineProps<{
  show: boolean;
  /** 库内全部模板（单选组） */
  templates: AccountTemplate[];
  /** 自动识别命中的推荐模板 id（置顶并标记）；无推荐传空串 */
  recommendedId: string;
  /** 推荐原因（如「网址含 github.com」） */
  recommendReason: string;
  /** 当前已装配的模板 id */
  selectedTemplateId: string;
  /** 字段已有数据的模板 id（标记「已填」） */
  filledTemplateIds: string[];
  /** 预置数据模组（多选组） */
  modules: FieldModule[];
  /** 当前已装配的模组 id */
  selectedModules: string[];
  /** 已填写数据的模组 id（标记「已填」） */
  filledModules: string[];
}>();

const emit = defineEmits<{
  (e: "update:show", v: boolean): void;
  /** 点「确定」时回传完整装配结果 */
  (e: "confirm", result: { templateId: string; moduleIds: string[] }): void;
}>();

// 弹窗内本地副本：点「确定」才生效，关闭则丢弃
const localTemplateId = ref("");
const localModuleIds = ref<string[]>([]);

const filledTplSet = computed(() => new Set(props.filledTemplateIds));
const filledModSet = computed(() => new Set(props.filledModules));
const localModSet = computed(() => new Set(localModuleIds.value));

/** 分段形态（两栏共用）：label 为空 = 无标题段（首段或推荐置顶段），不画分割线 */
interface Section<T> {
  label: string;
  items: T[];
}

/**
 * 左栏分段：按模组 group 字段把相邻同组切成一段（保持清单声明顺序），
 * 段间画带组标签的分割线（如「开发者」），通用段无标签。
 */
const moduleSections = computed<Section<FieldModule>[]>(() => {
  const sections: Section<FieldModule>[] = [];
  for (const m of props.modules) {
    const label = (m.group && MODULE_GROUP_LABELS[m.group]) || "";
    const last = sections[sections.length - 1];
    if (last && last.label === label) last.items.push(m);
    else sections.push({ label, items: [m] });
  }
  return sections;
});

/**
 * 右栏分段：推荐模板置顶成无标题段（打开即见），
 * 其余按来源归类成小节（生活 / 各社区包 / 自建）。
 */
const templateSections = computed<Section<AccountTemplate>[]>(() => {
  const sections = groupTemplatesByCategory(
    props.templates.filter((t) => t.id !== props.recommendedId)
  ).map((g) => ({ label: g.category, items: g.items }));
  const rec = props.recommendedId
    ? props.templates.filter((t) => t.id === props.recommendedId)
    : [];
  return rec.length ? [{ label: "", items: rec }, ...sections] : sections;
});

watch(
  () => props.show,
  (visible) => {
    if (!visible) return;
    localTemplateId.value = props.selectedTemplateId;
    localModuleIds.value = [...props.selectedModules];
  }
);

/** 模板单选互斥：再点已选中的即取消 */
function toggleTemplate(id: string) {
  localTemplateId.value = localTemplateId.value === id ? "" : id;
}

function toggleModule(id: string) {
  const idx = localModuleIds.value.indexOf(id);
  if (idx >= 0) localModuleIds.value.splice(idx, 1);
  else localModuleIds.value.push(id);
}

/** 模板一行摘要：字段 label 串联，让用户不点开就能知道装了什么 */
function templateSummary(t: AccountTemplate): string {
  const labels = t.fields.map((f) => f.label);
  if (!labels.length) return "无扩展字段";
  const s = labels.join("、");
  return s.length > 40 ? `${s.slice(0, 39)}…` : s;
}

function handleConfirm() {
  emit("confirm", {
    templateId: localTemplateId.value,
    moduleIds: [...localModuleIds.value],
  });
  emit("update:show", false);
}
</script>

<template>
  <n-modal
    :show="show"
    preset="card"
    style="width: min(760px, 94vw); max-height: 82vh; display: flex; flex-direction: column"
    content-style="flex: 1 1 auto; min-height: 0; display: flex; overflow: hidden"
    @update:show="emit('update:show', $event)"
  >
    <template #header>
      <div style="user-select: none" @mousedown="handleDragRegionMouseDown">装配</div>
    </template>

    <div class="two-col">
      <!-- 左栏放高频的「功能」，打开即见；右栏「类型」数量不定，两栏各自滚动互不影响 -->
      <div class="col">
        <div class="group-title">
          功能（可多选）
          <span class="group-hint">随时装卸，可叠加</span>
        </div>
        <div class="col-scroll">
          <div class="item-list">
            <template v-for="(sec, si) in moduleSections" :key="si">
              <div v-if="sec.label" class="section-divider">{{ sec.label }}</div>
              <div
                v-for="m in sec.items"
                :key="m.id"
                class="item-row"
                :class="{ selected: localModSet.has(m.id) }"
                @click="toggleModule(m.id)"
              >
                <n-checkbox
                  :checked="localModSet.has(m.id)"
                  @update:checked="toggleModule(m.id)"
                  @click.stop
                />
                <span class="item-icon">{{ m.icon }}</span>
                <div class="item-meta">
                  <div class="item-name">
                    {{ m.name }}
                    <n-tag
                      v-if="filledModSet.has(m.id)"
                      size="tiny"
                      :bordered="false"
                      type="success"
                    >
                      已填
                    </n-tag>
                  </div>
                  <div class="item-desc">{{ m.description }}</div>
                </div>
              </div>
            </template>
          </div>
        </div>
      </div>

      <div class="col">
        <div class="group-title">
          类型（选一个）
          <span class="group-hint">按账号类型附加成套字段</span>
        </div>
        <div class="col-scroll">
          <div class="item-list">
            <template v-for="(sec, si) in templateSections" :key="si">
              <div v-if="sec.label" class="section-divider">{{ sec.label }}</div>
              <div
                v-for="t in sec.items"
                :key="t.id"
                class="item-row"
                :class="{
                  selected: localTemplateId === t.id,
                  recommended: t.id === recommendedId,
                }"
                @click="toggleTemplate(t.id)"
              >
                <n-radio
                  :checked="localTemplateId === t.id"
                  @update:checked="toggleTemplate(t.id)"
                  @click.stop
                />
                <span class="item-icon">{{ t.icon || "📄" }}</span>
                <div class="item-meta">
                  <div class="item-name">
                    {{ t.name }}
                    <n-tag
                      v-if="t.id === recommendedId"
                      size="tiny"
                      :bordered="false"
                      type="info"
                    >
                      推荐
                    </n-tag>
                    <n-tag
                      v-if="filledTplSet.has(t.id)"
                      size="tiny"
                      :bordered="false"
                      type="success"
                    >
                      已填
                    </n-tag>
                  </div>
                  <div v-if="t.id === recommendedId && recommendReason" class="item-reason">
                    {{ recommendReason }}
                  </div>
                  <div class="item-desc">{{ templateSummary(t) }}</div>
                </div>
              </div>
            </template>
            <div v-if="!templates.length" class="item-empty">
              库内暂无模板，可在「模板管理」页创建
            </div>
          </div>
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
.group-title {
  font-size: 13px;
  font-weight: 500;
  margin-bottom: 6px;
  display: flex;
  align-items: baseline;
  gap: 8px;
}

.group-hint {
  font-size: 12px;
  font-weight: 400;
  color: var(--n-text-color-3, #909399);
}

/* 段分割线：横线带分组小字（左栏「开发者」、右栏各来源分类） */
.section-divider {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 10px 0 2px;
  font-size: 12px;
  color: var(--n-text-color-3, #909399);
  user-select: none;
}

.section-divider::before {
  content: "";
  flex: 1;
  height: 1px;
  background: var(--app-border-color);
}

.two-col {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: 1fr 1fr;
}

.col {
  display: flex;
  flex-direction: column;
  min-height: 0;
  min-width: 0;
}

.col + .col {
  padding-left: 16px;
  border-left: 1px solid var(--app-border-color);
}

/* 右内边距放在滚动容器上而不是外层 .col：滚动条贴容器右内缘，
 * 卡片随之左收 16px，滚动条与卡片之间就有了空隙，不再叠在列表上 */
.col-scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding-right: 16px;
}

.item-list {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.item-row {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 9px 12px;
  border: 1px solid var(--app-border-color);
  border-radius: 6px;
  cursor: pointer;
  transition:
    border-color 0.15s,
    background-color 0.15s;
}

.item-row:hover {
  background: var(--n-color-hover, rgba(0, 0, 0, 0.04));
}

.item-row.selected {
  border-color: rgba(64, 152, 252, 0.5);
  background: rgba(64, 152, 252, 0.06);
}

.item-row.recommended {
  border-color: rgba(64, 152, 252, 0.35);
}

.item-icon {
  font-size: 18px;
  line-height: 1.4;
}

.item-meta {
  flex: 1;
  min-width: 0;
}

.item-name {
  font-size: 13px;
  font-weight: 500;
  display: flex;
  align-items: center;
  gap: 6px;
}

.item-reason {
  font-size: 12px;
  color: var(--n-text-color-2, #606266);
  margin-top: 2px;
}

.item-desc {
  font-size: 12px;
  color: var(--n-text-color-3, #909399);
  margin-top: 2px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.item-empty {
  font-size: 12px;
  color: var(--n-text-color-3, #909399);
  padding: 8px 12px;
}
</style>
