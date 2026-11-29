import { useCallback } from "react";
import {
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
  type UseMutationResult,
} from "@tanstack/react-query";
import { folderIdentity } from "../../shared/folderIdentity.ts";
import { api, unwrap } from "../api.ts";
import { canUseOfflineFallback } from "../offline/runtime.ts";
import type {
  AudioTrackPreference,
  ShowTrackPreference,
  ShowTrackPreferences,
  SubtitleTrackPreference,
} from "../types.ts";

interface ShowPreferenceUpdate {
  readonly show: string;
  readonly audio?: AudioTrackPreference | null;
  readonly subtitle?: SubtitleTrackPreference | null;
}

const showPreferencesKey = ["show-preferences"] as const;

async function fetchShowPreferences(signal: AbortSignal): Promise<ShowTrackPreferences> {
  try {
    return unwrap(
      await api.api["show-preferences"].get({ fetch: { signal } }),
      "Show preferences request",
    );
  } catch (error: unknown) {
    if (canUseOfflineFallback(error)) {
      return {};
    }
    throw error;
  }
}

async function updateShowPreference(
  update: ShowPreferenceUpdate,
): Promise<{ readonly show: string; readonly preference: ShowTrackPreference }> {
  return unwrap(
    await api.api["show-preferences"].put(update),
    "Saving show track preferences",
  );
}

export const showPreferencesQuery = queryOptions({
  queryKey: showPreferencesKey,
  queryFn: ({ signal }) => fetchShowPreferences(signal),
});

function mergePreference(
  existing: ShowTrackPreference | undefined,
  update: ShowPreferenceUpdate,
): ShowTrackPreference {
  return {
    audio: update.audio === undefined ? (existing?.audio ?? null) : update.audio,
    subtitle: update.subtitle === undefined ? (existing?.subtitle ?? null) : update.subtitle,
  };
}

function useSaveShowPreference(): UseMutationResult<
  { readonly show: string; readonly preference: ShowTrackPreference },
  Error,
  ShowPreferenceUpdate
> {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: updateShowPreference,
    onMutate: (update) => {
      queryClient.setQueryData<ShowTrackPreferences>(showPreferencesKey, (current) => ({
        ...current,
        [update.show]: mergePreference(current?.[update.show], update),
      }));
    },
    onSuccess: (saved) => {
      queryClient.setQueryData<ShowTrackPreferences>(showPreferencesKey, (current) => ({
        ...current,
        [saved.show]: saved.preference,
      }));
    },
  });
}

export function useShowTrackPreference(folder: string | null) {
  const query = useQuery(showPreferencesQuery);
  const save = useSaveShowPreference();
  const showName = folder === null ? null : folderIdentity(folder).show;
  const handleAudioPreference = useCallback((audio: AudioTrackPreference) => {
    if (showName !== null) {
      save.mutate({ show: showName, audio });
    }
  }, [save, showName]);
  const handleSubtitlePreference = useCallback((subtitle: SubtitleTrackPreference) => {
    if (showName !== null) {
      save.mutate({ show: showName, subtitle });
    }
  }, [save, showName]);
  return {
    pending: query.status === "pending",
    preference: showName === null ? null : (query.data?.[showName] ?? null),
    handleAudioPreference,
    handleSubtitlePreference,
  };
}
