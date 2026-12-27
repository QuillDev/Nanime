export function streamUrl(rel: string): string {
  return `/stream?path=${encodeURIComponent(rel)}`;
}

export function subtitleUrl(rel: string, index: number, offset = 0): string {
  return `/subtitle?path=${encodeURIComponent(rel)}&index=${String(index)}&offset=${String(offset)}`;
}
