const VIDEO_EXTENSIONS = new Set([
  "mp4", "m4v", "webm", "mov", "mkv", "avi", "ts", "m2ts", "wmv", "flv", "mpg", "mpeg", "ogv", "3gp",
]);

const MEDIA_ACCEPT = [".torrent", ...[...VIDEO_EXTENSIONS].map((ext) => `.${ext}`)].join(",");
const SUBTITLE_ACCEPT = ".srt,.vtt,.ass,.ssa";

export interface UploadEventPayload {
  readonly kind: "media" | "subtitle";
  readonly state: "progress" | "done" | "error";
  readonly file: string;
  readonly fraction: number;
  readonly message: string;
}

type EmitUpload = (payload: UploadEventPayload) => void;

function extensionOf(name: string): string {
  return name.split(".").at(-1)?.toLocaleLowerCase() ?? "";
}

async function errorMessage(response: Response, fallback: string): Promise<string> {
  const raw = await response.text().catch(() => "");
  const body = raw.trim();
  return body === "" ? `${fallback} (${String(response.status)})` : body;
}

async function uploadTorrent(file: File, folder: string): Promise<void> {
  const form = new FormData();
  form.append("torrent", file, file.name);
  form.append("showFolder", folder);
  const response = await fetch("/api/torrents", { method: "POST", body: form, credentials: "same-origin" });
  if (!response.ok) {
    throw new Error(await errorMessage(response, "Could not add torrent"));
  }
}

interface PreparedUpload {
  readonly id: string;
  readonly chunkSize: number;
}

interface ChunkContext {
  readonly file: File;
  readonly upload: PreparedUpload;
  readonly onReceived: (bytes: number) => void;
}

async function sendChunk(context: ChunkContext, offset: number): Promise<number> {
  const { file, upload } = context;
  const end = Math.min(file.size, offset + upload.chunkSize);
  const form = new FormData();
  form.append("chunk", new File([file.slice(offset, end)], "chunk", { type: "application/octet-stream" }), "chunk");
  form.append("offset", String(offset));
  const response = await fetch(`/api/media/uploads/${encodeURIComponent(upload.id)}`, {
    method: "POST",
    body: form,
    credentials: "same-origin",
  });
  if (!response.ok) {
    throw new Error(await errorMessage(response, "Could not upload chunk"));
  }
  const data = (await response.json()) as { received?: number };
  return typeof data.received === "number" ? data.received : end;
}

async function uploadChunkLoop(context: ChunkContext, offset: number): Promise<void> {
  if (offset >= context.file.size) {
    return;
  }
  const next = await sendChunk(context, offset);
  context.onReceived(next);
  return uploadChunkLoop(context, next);
}

async function finishVideoUpload(uploadId: string): Promise<void> {
  const complete = await fetch(`/api/media/uploads/${encodeURIComponent(uploadId)}/complete`, {
    method: "POST",
    credentials: "same-origin",
  });
  if (!complete.ok) {
    throw new Error(await errorMessage(complete, "Could not finish upload"));
  }
}

async function cancelVideoUpload(uploadId: string): Promise<void> {
  await fetch(`/api/media/uploads/${encodeURIComponent(uploadId)}`, {
    method: "DELETE",
    credentials: "same-origin",
  }).catch(() => undefined);
}

async function uploadVideo(file: File, folder: string, onReceived: (bytes: number) => void): Promise<void> {
  const start = await fetch("/api/media/uploads", {
    method: "POST",
    credentials: "same-origin",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ fileName: file.name, folder, size: file.size }),
  });
  if (!start.ok) {
    throw new Error(await errorMessage(start, "Could not start upload"));
  }
  const upload = (await start.json()) as PreparedUpload;
  try {
    await uploadChunkLoop({ file, upload, onReceived }, 0);
    await finishVideoUpload(upload.id);
  } catch (error) {
    await cancelVideoUpload(upload.id);
    throw error;
  }
}

interface BatchRun {
  readonly files: readonly File[];
  readonly folder: string;
  readonly emit: EmitUpload;
}

async function runTorrents(batch: BatchRun, index: number): Promise<void> {
  const file = batch.files[index];
  if (file === undefined) {
    return;
  }
  batch.emit({ kind: "media", state: "progress", file: file.name, fraction: 0, message: `Adding ${file.name}…` });
  await uploadTorrent(file, batch.folder);
  return runTorrents(batch, index + 1);
}

interface VideoBatchRun extends BatchRun {
  readonly totalBytes: number;
}

async function runVideos(batch: VideoBatchRun, index: number, completed: number): Promise<void> {
  const file = batch.files[index];
  if (file === undefined) {
    return;
  }
  await uploadVideo(file, batch.folder, (received) => {
    const fraction = batch.totalBytes > 0 ? Math.min(1, (completed + received) / batch.totalBytes) : 1;
    batch.emit({
      kind: "media",
      state: "progress",
      file: file.name,
      fraction,
      message: `Uploading ${file.name} (${String(Math.round(fraction * 100))}%)`,
    });
  });
  return runVideos(batch, index + 1, completed + file.size);
}

async function uploadMediaBatch(files: readonly File[], folder: string, emit: EmitUpload): Promise<void> {
  const torrents = files.filter((file) => extensionOf(file.name) === "torrent");
  const videos = files.filter((file) => VIDEO_EXTENSIONS.has(extensionOf(file.name)));
  if (torrents.length === 0 && videos.length === 0) {
    emit({ kind: "media", state: "error", file: "", fraction: 0, message: "Choose a .torrent or video file." });
    return;
  }
  const totalBytes = videos.reduce((sum, file) => sum + file.size, 0);
  await runTorrents({ files: torrents, folder, emit }, 0);
  await runVideos({ files: videos, folder, emit, totalBytes }, 0, 0);
  const count = torrents.length + videos.length;
  emit({
    kind: "media",
    state: "done",
    file: files[0]?.name ?? "",
    fraction: 1,
    message: count === 1 ? `Uploaded ${files[0]?.name ?? "file"}.` : `Uploaded ${String(count)} files.`,
  });
}

interface SubtitleUpload {
  readonly file: File;
  readonly path: string;
  readonly offsetSeconds: number;
}

async function uploadSubtitleFile(upload: SubtitleUpload, emit: EmitUpload): Promise<void> {
  const { file, path, offsetSeconds } = upload;
  emit({ kind: "subtitle", state: "progress", file: file.name, fraction: 0.2, message: `Uploading ${file.name}…` });
  const form = new FormData();
  form.append("path", path);
  form.append("subtitle", file, file.name);
  form.append("offsetSeconds", String(offsetSeconds));
  const response = await fetch("/api/subtitles", { method: "POST", body: form, credentials: "same-origin" });
  if (!response.ok) {
    throw new Error(await errorMessage(response, "Could not upload subtitle"));
  }
  emit({ kind: "subtitle", state: "done", file: file.name, fraction: 1, message: `Added ${file.name}.` });
}

export interface PickUploadOptions {
  readonly kind: "media" | "subtitle";
  readonly folder?: string | undefined;
  readonly path?: string | undefined;
  readonly offsetSeconds?: number | undefined;
}

async function runPickedFiles(options: PickUploadOptions, files: readonly File[], emit: EmitUpload): Promise<void> {
  try {
    if (options.kind === "media") {
      await uploadMediaBatch(files, options.folder ?? "", emit);
    } else if (files[0] !== undefined) {
      await uploadSubtitleFile(
        { file: files[0], path: options.path ?? "", offsetSeconds: options.offsetSeconds ?? 0 },
        emit,
      );
    }
  } catch (error: unknown) {
    const message = error instanceof Error ? error.message : "Upload failed.";
    emit({ kind: options.kind, state: "error", file: files[0]?.name ?? "", fraction: 0, message });
  }
}

export function pickAndUpload(options: PickUploadOptions, emit: EmitUpload): void {
  const input = document.createElement("input");
  input.type = "file";
  input.accept = options.kind === "media" ? MEDIA_ACCEPT : SUBTITLE_ACCEPT;
  input.multiple = options.kind === "media";
  input.style.display = "none";
  document.body.append(input);
  const cleanup = () => {
    input.remove();
  };
  input.addEventListener("cancel", cleanup, { once: true });
  input.addEventListener("change", () => {
    const files = input.files === null ? [] : [...input.files];
    cleanup();
    if (files.length > 0) {
      void runPickedFiles(options, files, emit);
    }
  }, { once: true });
  input.click();
}
