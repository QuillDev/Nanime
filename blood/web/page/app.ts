/** The app's module, called with bytes instead of pointers. */
interface Exports {
  readonly memory: WebAssembly.Memory;
  readonly blood_alloc: (size: number, align: number) => number;
  readonly blood_free: (at: number, size: number) => void;
  // Each takes the time, then the numbers in `window.blood`, then where its bytes are.
  readonly nanime_open: (...numbers: number[]) => bigint;
  readonly nanime_reply: (id: bigint, ...numbers: number[]) => void;
  readonly nanime_art: (id: bigint, ...numbers: number[]) => void;
  readonly nanime_event: (id: bigint, ...numbers: number[]) => void;
  readonly nanime_pointer: (id: bigint, ...numbers: number[]) => number;
  readonly nanime_turn: (id: bigint, ...numbers: number[]) => number;
}
export type { Exports };

export interface Reply { readonly id: number; readonly status: number; readonly body: Uint8Array }

export interface App {
  readonly event: (json: string) => void;
  readonly reply: (reply: Reply) => void;
  readonly art: (key: string, picture: ImageData) => void;
  readonly pointer: (x: number, y: number) => boolean;
  readonly turn: () => boolean;
}

export function openApp(wasm: Exports, from: string): App {
  const encoder = new TextEncoder();
  function lend<T>(bytes: Uint8Array, use: (at: number, size: number) => T): T {
    const at = wasm.blood_alloc(Math.max(1, bytes.length), 16) >>> 0;
    new Uint8Array(wasm.memory.buffer, at, bytes.length).set(bytes);
    const result = use(at, bytes.length);
    wasm.blood_free(at, Math.max(1, bytes.length));
    return result;
  }
  const id = lend(encoder.encode(from), (at, size) => wasm.nanime_open(innerWidth, innerHeight, performance.now(), at, size));
  return {
    event(json) { lend(encoder.encode(json), (at, size) => { wasm.nanime_event(id, performance.now(), at, size); }); },
    reply({ id: request, status, body }) { lend(body, (at, size) => { wasm.nanime_reply(id, performance.now(), request, status, at, size); }); },
    art(key, { data, width, height }) {
      lend(encoder.encode(key), (name, nameSize) => {
        lend(new Uint8Array(data.buffer), (at, size) => { wasm.nanime_art(id, width, height, name, nameSize, at, size); });
      });
    },
    pointer: (x, y) => wasm.nanime_pointer(id, x, y, performance.now()) === 1,
    turn: () => wasm.nanime_turn(id, innerWidth, innerHeight, performance.now()) === 1,
  };
}
