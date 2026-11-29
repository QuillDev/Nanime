import { z } from "zod";
import type {
  AudioTrackPreference,
  ShowTrackPreference,
  ShowTrackPreferences,
  SubtitleTrackPreference,
} from "../shared/audioLanguage.ts";
import { showForRel } from "../shared/folderIdentity.ts";
import {
  UserShowPreferenceRowSchema,
  db,
  execute,
  queryOne,
  queryRows,
  type UserShowPreferenceRow,
} from "./database.ts";

const trackText = z.string().trim().min(1).max(200);
const AudioPreferenceSchema = z.object({ language: trackText, label: trackText });
const SubtitlePreferenceSchema = z.union([
  z.object({ mode: z.literal("off") }),
  z.object({ mode: z.literal("track"), language: trackText, label: trackText }),
]);
const UpdateShowPreferenceSchema = z.object({
  show: z.string().trim().min(1).max(500),
  audio: AudioPreferenceSchema.nullable().optional(),
  subtitle: SubtitlePreferenceSchema.nullable().optional(),
});

function rowSubtitlePreference(row: UserShowPreferenceRow): SubtitleTrackPreference | null {
  if (row.subtitle_mode === "off") {
    return { mode: "off" };
  }
  if (row.subtitle_mode === "track" && row.subtitle_language !== null && row.subtitle_label !== null) {
    return { mode: "track", language: row.subtitle_language, label: row.subtitle_label };
  }
  return null;
}

function rowToPreference(row: UserShowPreferenceRow): ShowTrackPreference {
  const audio: AudioTrackPreference | null = row.audio_language !== null && row.audio_label !== null
    ? { language: row.audio_language, label: row.audio_label }
    : null;
  return { audio, subtitle: rowSubtitlePreference(row) };
}

function showPreferenceRow(userId: number, show: string): UserShowPreferenceRow | null {
  return queryOne(
    db.selectFrom("user_show_preferences")
      .selectAll()
      .where("user_id", "=", userId)
      .where("show", "=", show),
    UserShowPreferenceRowSchema,
  );
}

export function showAudioPreferenceForRel(userId: number, rel: string): AudioTrackPreference | null {
  const row = showPreferenceRow(userId, showForRel(rel));
  return row === null ? null : rowToPreference(row).audio;
}

export function showPreferencesResponse(userId: number): Response {
  const rows = queryRows(
    db.selectFrom("user_show_preferences").selectAll().where("user_id", "=", userId),
    UserShowPreferenceRowSchema,
  );
  const preferences: ShowTrackPreferences = Object.fromEntries(
    rows.map((row) => [row.show, rowToPreference(row)]),
  );
  return Response.json(preferences);
}

function mergedPreference(
  existing: ShowTrackPreference | null,
  update: z.infer<typeof UpdateShowPreferenceSchema>,
): ShowTrackPreference {
  return {
    audio: update.audio === undefined ? (existing?.audio ?? null) : update.audio,
    subtitle: update.subtitle === undefined ? (existing?.subtitle ?? null) : update.subtitle,
  };
}

export async function updateShowPreferenceResponse(req: Request, userId: number): Promise<Response> {
  const parsed = UpdateShowPreferenceSchema.safeParse(await req.json().catch(() => null));
  if (!parsed.success) {
    return new Response("Invalid track preference", { status: 400 });
  }
  const { show } = parsed.data;
  const existing = showPreferenceRow(userId, show);
  const next = mergedPreference(existing === null ? null : rowToPreference(existing), parsed.data);
  const values = {
    user_id: userId,
    show,
    audio_language: next.audio?.language ?? null,
    audio_label: next.audio?.label ?? null,
    subtitle_mode: next.subtitle?.mode ?? null,
    subtitle_language: next.subtitle?.mode === "track" ? next.subtitle.language : null,
    subtitle_label: next.subtitle?.mode === "track" ? next.subtitle.label : null,
    updated_at: Date.now(),
  };
  execute(
    db.insertInto("user_show_preferences")
      .values(values)
      .onConflict((conflict) => conflict.columns(["user_id", "show"]).doUpdateSet({
        audio_language: values.audio_language,
        audio_label: values.audio_label,
        subtitle_mode: values.subtitle_mode,
        subtitle_language: values.subtitle_language,
        subtitle_label: values.subtitle_label,
        updated_at: values.updated_at,
      })),
  );
  return Response.json({ show, preference: next });
}

export function showPreferencesRoute(
  pathname: string,
  req: Request,
  userId: number,
): Response | Promise<Response> | null {
  if (pathname !== "/api/show-preferences") {
    return null;
  }
  if (req.method === "GET") {
    return showPreferencesResponse(userId);
  }
  return req.method === "PUT" ? updateShowPreferenceResponse(req, userId) : null;
}
