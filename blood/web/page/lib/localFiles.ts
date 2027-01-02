/** Where saved episodes live: one file per copy, in the browser's private storage. */
const PARTIAL = ".part";

export async function episodeFolder(): Promise<FileSystemDirectoryHandle> {
  const root = await navigator.storage.getDirectory();
  return await root.getDirectoryHandle("episodes", { create: true });
}

/** A copy keeps this name until all of it is here. */
export const partialName = (key: string): string => `${key}${PARTIAL}`;

export interface LocalFile { readonly key: string; readonly got: number; readonly done: boolean }

export async function localFiles(): Promise<LocalFile[]> {
  const files: LocalFile[] = [];
  const folder = await episodeFolder();
  for await (const [name, handle] of folder.entries()) {
    if (handle instanceof FileSystemFileHandle) {
      const { size } = await handle.getFile();
      const done = !name.endsWith(PARTIAL);
      files.push({ key: done ? name : name.slice(0, -PARTIAL.length), got: size, done });
    }
  }
  return files;
}
