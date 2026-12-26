/**
 * CodeMirror 测量文本时要用 Range 的客户端矩形；jsdom 不实现这两个方法，
 * 编辑器一挂载就会抛错。这里在它们缺失时补上最小实现：
 * 真实浏览器里这两个方法本来就存在，这里什么都不做。
 */
export function ensureRangeRects(): void {
  if (typeof Range === 'undefined' || typeof Range.prototype.getClientRects === 'function') {
    return;
  }
  Range.prototype.getClientRects = function getClientRects(): DOMRectList {
    return {
      length: 0,
      item: () => null,
      [Symbol.iterator]: function* iterate() {},
    } as unknown as DOMRectList;
  };
  Range.prototype.getBoundingClientRect = function getBoundingClientRect(): DOMRect {
    return new DOMRect(0, 0, 0, 0);
  };
}
