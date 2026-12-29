import { ref } from "vue";
import { api } from "../api";

// Favicon 缓存: domain -> base64 data-url
// 模块级单例：跨视图/跨挂载共享，应用生命周期内同一域名最多向后端查询一次。
const faviconCache = ref<Record<string, string>>({});

// 本次运行内已知失败的域名（后端 .failed 标记或读取失败），不再重复探测
const failedDomains = new Set<string>();

// 正在请求中的域名，防止组件快速重挂载时重复发起 IPC
const inflight = new Set<string>();

/** 限流加载 favicons，批量更新减少 re-render；已缓存/已失败/进行中的域名直接跳过 */
async function ensureFavicons(domains: string[]): Promise<void> {
  const concurrency = 3;
  let i = 0;
  const pending: Record<string, string> = {};
  let timer: ReturnType<typeof setTimeout> | null = null;
  function flush() {
    const keys = Object.keys(pending);
    if (keys.length > 0) {
      faviconCache.value = { ...faviconCache.value, ...pending };
      keys.forEach((k) => delete pending[k]);
    }
    timer = null;
  }
  async function next() {
    while (i < domains.length) {
      const domain = domains[i++];
      if (faviconCache.value[domain] || failedDomains.has(domain) || inflight.has(domain)) continue;
      inflight.add(domain);
      try {
        const dataUrl = await api.cacheFavicon(domain);
        pending[domain] = dataUrl;
        if (Object.keys(pending).length >= 5) flush();
        else if (!timer) timer = setTimeout(flush, 200);
      } catch {
        failedDomains.add(domain);
      } finally {
        inflight.delete(domain);
      }
    }
  }
  const workers = Array.from({ length: Math.min(concurrency, domains.length) }, () => next());
  await Promise.all(workers);
  flush();
}

/** 获取已缓存的 favicon data-url，未缓存时返回空串 */
function getFavicon(domain: string): string {
  return faviconCache.value[domain] || "";
}

export { ensureFavicons, getFavicon };
