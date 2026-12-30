interface NativeWindow<Exports> {
  readonly wasm: Exports;
  readonly signal: AbortSignal;
  readonly fail: (error: Error) => void;
  readonly wake: () => void;
  readonly run: (step: () => boolean) => void;
}
interface WindowOptions {
  readonly file: string;
  readonly transparent: boolean;
  readonly ready: Promise<unknown>;
  readonly imports: Readonly<Record<string, (at: number, length: number) => void>>;
  readonly onError: (error: Error) => void;
}
export function createWindow<Exports>(options: WindowOptions): Promise<NativeWindow<Exports>>;
