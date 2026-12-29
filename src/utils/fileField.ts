/**
 * 文件型字段（TemplateFieldType "file"）的值编码 / 解码。
 *
 * 字段值仍是 custom_fields 里的一个字符串：JSON 文本 `{ kind: "file", name, size, data }`，data 为 base64。
 * kind 必须放在第一个键——Rust 端 normalize_custom_fields 靠开头标记 `{"kind":"file"` 识别，
 * 改用更大的长度上限（FILE_FIELD_VALUE_MAX），普通文本值仍按 4096 截断。两边标记要一致。
 */
import type { FileBytes } from "../api";

export interface FileFieldValue {
  name: string;
  size: number;
  data: string;
}

/** 读入结果 → 字段值 */
export function encodeFileValue(f: FileBytes): string {
  return JSON.stringify({ kind: "file", name: f.name, size: f.size, data: f.data });
}

/** 字段值 → 文件信息；空值 / 损坏值一律视为「未选文件」 */
export function parseFileValue(v: string | null | undefined): FileFieldValue | null {
  if (!v || !v.startsWith('{"kind":"file"')) return null;
  try {
    const o = JSON.parse(v) as Partial<FileFieldValue> & { kind?: string };
    if (o.kind !== "file" || typeof o.data !== "string") return null;
    return {
      name: typeof o.name === "string" ? o.name : "",
      size: Number(o.size) || 0,
      data: o.data,
    };
  } catch {
    return null;
  }
}

/** 1024 进制的友好大小：2232 → "2.2 KB" */
export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(n < 10 * 1024 ? 1 : 0)} KB`;
  return `${(n / (1024 * 1024)).toFixed(1)} MB`;
}
