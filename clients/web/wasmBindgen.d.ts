declare module "*/generated/nanime.js" {
  export interface InitOutput {
    readonly memory: WebAssembly.Memory;
  }
  export function bindMedia(handler: (json: string) => void): void;
  export function mediaEvent(json: string): void;
  export function navigateBack(): void;
  export function start(): void;
  export default function init(): Promise<InitOutput>;
}
