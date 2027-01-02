/** What workers can do with private files. TypeScript only knows these in a worker's own library. */
interface FileSystemSyncAccessHandle {
  readonly close: () => void;
  readonly flush: () => void;
  readonly getSize: () => number;
  readonly truncate: (size: number) => void;
  readonly write: (bytes: Uint8Array, options: { readonly at: number }) => number;
}
interface FileSystemFileHandle {
  readonly createSyncAccessHandle: () => Promise<FileSystemSyncAccessHandle>;
  readonly move: (name: string) => Promise<void>;
}
