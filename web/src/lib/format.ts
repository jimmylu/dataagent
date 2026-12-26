const numberFormat = new Intl.NumberFormat('zh-CN');

/** 数字加千分位，配合等宽数字字体按位对齐。 */
export function formatNumber(value: number): string {
  return numberFormat.format(value);
}

function pad(value: number): string {
  return String(value).padStart(2, '0');
}

/** ISO 时间按本地时区显示为 YYYY-MM-DD HH:mm；无法解析时原样返回。 */
export function formatDateTime(value: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) {
    return value;
  }
  return [
    `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`,
    `${pad(date.getHours())}:${pad(date.getMinutes())}`,
  ].join(' ');
}
