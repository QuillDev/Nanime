/** Carries out what the app asks of the page. */
import { z } from "zod";
import { mediaHost } from "../../../clients/web/media.ts";
import { leaveFor } from "./arrival.ts";
import { artwork } from "./art.ts";
import { keep, keepParty, keepSaves, partyKeep, partyRecall, partyTicket, recall, recallParty, recallSaves, ticket } from "./storage.ts";

const request = z.object({ op: z.literal("http"), id: z.uint32(), method: z.string(), path: z.string().startsWith("/"), body: z.string().nullable() });
export type Request = z.infer<typeof request>;
export type Artwork = z.infer<typeof artwork>;

const visit = z.object({ op: z.literal("visit"), url: z.url({ protocol: /^https$/u }) });
const when = z.object({ op: z.literal("when"), times: z.array(z.number()) });
const app = z.object({ op: z.literal("app"), code: z.string() });
const leave = z.object({ op: z.literal("leave"), path: z.literal("/api/auth/anilist/start") });

interface Moment { readonly at: number; readonly day: string; readonly time: string }

function dayName(date: Date): string {
  const now = new Date();
  if (date.toDateString() === now.toDateString()) {
    return "Today";
  }
  if (date.toDateString() === new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1).toDateString()) {
    return "Yesterday";
  }
  const options: Intl.DateTimeFormatOptions = { month: "short", day: "numeric" };
  if (date.getFullYear() !== now.getFullYear()) {
    options.year = "numeric";
  }
  return date.toLocaleDateString("en-US", options);
}

/** A moment as people here would say it, such as Today or Dec 4. */
function moment(at: number): Moment {
  const date = new Date(at);
  return { at, day: dayName(date), time: date.toLocaleTimeString("en-US", { hour: "numeric", minute: "2-digit" }).replace("\u202F", " ") };
}

function openApp(code: string): void {
  const back = encodeURIComponent(location.href);
  location.assign(`intent://link?code=${encodeURIComponent(code)}#Intent;scheme=nanime;package=dev.nanime.android;S.browser_fallback_url=${back};end`);
}

/** Runs `run` for a command that fits `schema`, and says whether it did. */
function on<T>(schema: z.ZodType<T>, run: (command: T) => void): (value: unknown) => boolean {
  return (value) => {
    const command = schema.safeParse(value);
    if (command.success) {
      run(command.data);
    }
    return command.success;
  };
}

interface Host {
  readonly tell: (json: string) => void;
  readonly ask: (request: Request) => void;
  readonly paint: (picture: Artwork) => void;
}

export function commands({ tell, ask, paint }: Host): (json: string) => void {
  const media = mediaHost((json) => {
    // A setup link opened in this tab starts over, so its token leaves the address first.
    if (location.hash.startsWith("#setup=")) {
      location.reload();
    } else {
      tell(json);
    }
  });
  const known = [
    on(artwork, paint),
    on(request, ask),
    on(keep, keepSaves),
    on(recall, ({ user }) => { tell(recallSaves(user)); }),
    on(partyRecall, ({ user }) => { tell(recallParty(user)); }),
    on(partyTicket, () => { tell(JSON.stringify({ ticket: ticket() })); }),
    on(partyKeep, keepParty),
    on(when, ({ times }) => { tell(JSON.stringify({ when: times.map((at) => moment(at)) })); }),
    on(app, ({ code }) => { openApp(code); }),
    on(visit, ({ url }) => { open(url, "_blank", "noopener"); }),
    on(leave, ({ path }) => { leaveFor(path); }),
  ];
  return (json) => {
    const command: unknown = JSON.parse(json);
    if (!known.some((run) => run(command))) {
      media(json);
    }
  };
}
