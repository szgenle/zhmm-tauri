import jsQR from "jsqr";

/** 解码图片的边长上限：超出的截图按比例缩小，控制 jsQR 耗时 */
const MAX_EDGE = 1600;

function loadImage(url: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error("图片无法读取（可能为不支持的格式）"));
    img.src = url;
  });
}

/**
 * 从图片（截图/照片）识别二维码，返回解码出的文本。
 * 识别不到二维码时抛错，由调用方负责提示。
 */
export async function decodeQrImage(file: Blob): Promise<string> {
  const url = URL.createObjectURL(file);
  try {
    const img = await loadImage(url);
    const scale = Math.min(
      1,
      MAX_EDGE / Math.max(img.naturalWidth, img.naturalHeight)
    );
    const w = Math.max(1, Math.round(img.naturalWidth * scale));
    const h = Math.max(1, Math.round(img.naturalHeight * scale));
    const canvas = document.createElement("canvas");
    canvas.width = w;
    canvas.height = h;
    const ctx = canvas.getContext("2d", { willReadFrequently: true });
    if (!ctx) throw new Error("无法创建画布");
    ctx.drawImage(img, 0, 0, w, h);
    const imageData = ctx.getImageData(0, 0, w, h);
    const result = jsQR(imageData.data, w, h);
    if (!result || !result.data) {
      throw new Error("未识别到二维码：请确认为清晰的二维码截图（三个角定位框完整）");
    }
    return result.data;
  } finally {
    URL.revokeObjectURL(url);
  }
}
