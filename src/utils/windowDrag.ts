import { getCurrentWindow } from "@tauri-apps/api/window";

/**
 * 窗口拖动区 mousedown 处理：左键按下拖动窗口，双击最大化/还原（macOS 标准行为）。
 * 供主窗口标题栏及弹窗/抽屉标题栏共用——遮罩盖住主标题栏时仍可拖动窗口。
 */
export async function handleDragRegionMouseDown(e: MouseEvent): Promise<void> {
  if (e.buttons !== 1) return;
  e.preventDefault();
  try {
    const win = getCurrentWindow();
    if (e.detail === 2) {
      await win.toggleMaximize();
    } else {
      await win.startDragging();
    }
  } catch {
    // 忽略：非 Tauri 环境或权限不足
  }
}
