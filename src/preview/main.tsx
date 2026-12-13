import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { PlayerPreview, ShowPreview, MatchPreview } from "./PlayerPreview.tsx";
import { SessionProviders } from "../components/SessionProviders.tsx";
import { HomePreview, type HomeState } from "./homePreview.tsx";
import { AdminPreview, ProfilePreview, SkeletonPreview } from "./AppPreviews.tsx";
import { isAdminTab, type AdminTab } from "../hooks/useMediaRoute.ts";
import { readyReadiness, renameStateShow, seasonsState, seedSeasons } from "./seasonsFixtures.ts";
import "../styles.css";
import {
  installTvRemote, SignInPreview, seedSignIn, previewJobs, previewProgress, previewReadiness, previewShow, previewUser,
  type PreviewState,
} from "./fixtures.ts";

installTvRemote();

/**
 * Design preview: the real show page rendered from fixtures, no backend.
 * Open /preview/?state=loading|needs|partial|transcoding|ready (show page)
 * ?state=seasons|seasons-movie|seasons-release|seasons-about (a show with several seasons)
 * ?state=home-watching|home-fresh|home-finished (library home: shows in progress, none started, all watched)
 * ?state=profile|profile-open (profile page)
 * ?state=rename-episodes|rename-episode (rename dialogs over a release folder), organized (renamed season)
 * ?state=player|player-episodes|player-tracks|player-subtitles|player-size (the player and its side panels),
 * player-party-start|player-party|player-party-crowded|player-party-leave (its watch-together panel),
 * login-tv|link|link-code (TV sign-in with a phone)
 * or ?state=skeleton-home|show|results|profile|admin (loading placeholders) under `bun run dev`.
 */
const STATES = new Set<PreviewState>(["loading", "needs", "partial", "transcoding", "ready"]);
const HOME_STATES = new Set<HomeState>(["watching", "fresh", "finished"]);
const requested = new URL(globalThis.location.href).searchParams.get("state") ?? "";
const homeState = HOME_STATES.has(requested.replace(/^home-/u, "") as HomeState) && requested.startsWith("home-")
  ? requested.replace(/^home-/u, "") as HomeState
  : null;
const state: PreviewState = STATES.has(requested as PreviewState) ? requested as PreviewState : "needs";

// API calls never settle, so seeded data stays on screen and nothing polls a server.
const realFetch = globalThis.fetch.bind(globalThis);
const pending = Promise.withResolvers<Response>().promise;
globalThis.fetch = Object.assign(
  (input: RequestInfo | URL, init?: RequestInit): Promise<Response> => (
    String(input instanceof Request ? input.url : input).includes("/api/") ? pending : realFetch(input, init)
  ),
  { preconnect: globalThis.fetch.preconnect },
);

const client = new QueryClient({ defaultOptions: { queries: { staleTime: Number.POSITIVE_INFINITY, retry: false } } });
const renameState = requested === "rename-episodes" || requested === "rename-episode";
const franchise = seasonsState(requested);
const shownShow = renameStateShow(requested) ?? franchise?.show ?? previewShow;
seedSeasons(client, requested);
if (shownShow !== previewShow) {
  client.setQueryData(["playback-readiness", ...shownShow.entries.map((entry) => entry.rel)], readyReadiness(shownShow));
}
// "rename-episodes" opens the season menu's Rename episodes; "rename-episode" the first episode's Rename.
if (renameState) {
  setTimeout(() => {
    const menu = requested === "rename-episodes" ? "summary[aria-label^='More actions']" : "summary[aria-label='Episode actions']";
    document.querySelector<HTMLElement>(menu)?.click();
    setTimeout(() => {
      [...document.querySelectorAll<HTMLButtonElement>("details[open] [role=menuitem]")].find((item) => item.textContent.startsWith("Rename"))?.click();
    }, 100);
  }, 400);
}
const streamed = previewShow.entries.map((entry) => entry.rel);
// "loading" leaves readiness unanswered, the moment before the server replies.
if (state !== "loading") {
  client.setQueryData(["playback-readiness", ...streamed], previewReadiness(state));
}
client.setQueryData(["transcodes"], previewJobs(state));
seedSignIn(client);

const profileState = requested === "profile" || requested === "profile-open";
// "profile-open" expands every section so their contents can be reviewed.
if (requested === "profile-open") {
  setTimeout(() => {
    for (const section of document.querySelectorAll("details")) {
      section.open = true;
    }
  }, 300);
}

const container = document.querySelector("#root");
if (container === null) {
  throw new Error("Root container #root is missing");
}
const adminRequest = requested.startsWith("admin-users-") ? "admin-users" : { "admin-find-results": "admin-find", "admin-find-torrents": "admin-find", "admin-find-show": "admin-find", "admin-find-sources": "admin-find", "admin-videos-selected": "admin-videos", "admin-agents-new": "admin-agents", "admin-agents-created": "admin-agents", "admin-agents-created-codex": "admin-agents", "admin-agents-created-claude": "admin-agents", "admin-notifications": "admin-downloads", "admin-notifications-match": "admin-downloads", "admin-account": "admin-downloads" }[requested] ?? requested;
const adminTab = adminRequest.startsWith("admin-") && isAdminTab(adminRequest.slice(6)) ? adminRequest.slice(6) as AdminTab : null;
// "admin-users-invite" opens the invite dialog; "admin-agents-new" the new agent key dialog.
if (requested === "admin-users-invite" || requested === "admin-agents-new") {
  setTimeout(() => {
    [...document.querySelectorAll<HTMLButtonElement>("main header button")].at(0)?.click();
  }, 400);
}
const accountAction = requested.slice("admin-users-".length);
if (requested.startsWith("admin-users-") && ["menu", "password", "reset", "deactivate", "reactivate", "delete", "inactive"].includes(accountAction)) {
  setTimeout(() => {
    const name = accountAction === "reactivate" || accountAction === "inactive" ? "yu" : "mika";
    document.querySelector(`button[aria-label="Manage ${name}"]`)?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    requestAnimationFrame(() => {
      const items = document.querySelectorAll<HTMLElement>("[role=menuitem]");
      [...items].find((item) => item.textContent?.toLowerCase().includes(accountAction))?.click();
    });
  }, 400);
}
if (requested === "admin-users-replace" || requested === "admin-users-cancel") {
  setTimeout(() => {
    const label = requested === "admin-users-replace" ? "New link" : "Cancel invite";
    [...document.querySelectorAll<HTMLButtonElement>("main li button")].find((button) => button.textContent === label)?.click();
  }, 400);
}
// "admin-notifications" opens the header notification bell; "-match" also opens the first show's match dialog.
if (requested.startsWith("admin-notifications")) {
  setTimeout(() => {
    document.querySelector<HTMLButtonElement>("button[aria-label=Notifications]")?.click();
    if (requested === "admin-notifications-match") {
      document.querySelector<HTMLButtonElement>("[popover] section button")?.click();
    }
  }, 400);
}
// "admin-find-results" searches "ferry"; "-torrents" searches "lantern" (torrent results without art);
// "-show" opens the first result; "-sources" opens the sources list and a source's settings.
if (requested.startsWith("admin-find-")) {
  setTimeout(() => {
    const input = document.querySelector<HTMLInputElement>("input[aria-label='Search for a show']");
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(input, requested === "admin-find-torrents" ? "lantern" : "ferry");
    input?.dispatchEvent(new Event("input", { bubbles: true }));
    setTimeout(() => {
      input?.form?.requestSubmit();
      if (requested === "admin-find-sources") {
        document.querySelector<HTMLElement>("main details > summary")?.click();
        document.querySelector<HTMLElement>("main details li details > summary")?.click();
      }
    }, 100);
    if (requested === "admin-find-show") {
      setTimeout(() => document.querySelector<HTMLButtonElement>("main ul li button")?.click(), 300);
    }
  }, 400);
}
// "admin-agents-created-codex|claude" picks that agent's setup prompt.
if (requested.startsWith("admin-agents-created-")) {
  setTimeout(() => {
    const choice = document.querySelector<HTMLInputElement>(`input[name=agent-kind][value=${requested.slice("admin-agents-created-".length)}]`);
    choice?.click();
    choice?.focus();
  }, 400);
}
// "admin-account" opens the avatar menu.
if (requested === "admin-account") {
  setTimeout(() => {
    document.querySelector<HTMLButtonElement>("button[aria-label=Account]")?.click();
  }, 400);
}
// "admin-videos-selected" expands the first show and selects it, so the bulk bar shows.
if (requested === "admin-videos-selected") {
  setTimeout(() => {
    const show = [...document.querySelectorAll("main ul > li[data-state]")].at(3);
    show?.querySelector<HTMLButtonElement>("[data-slot=collapsible-trigger]")?.click();
    show?.querySelector<HTMLInputElement>("input[type=checkbox]")?.click();
  }, 400);
}

// The player and sign-in states; otherwise the show page.
function PagePreview(): React.JSX.Element {
  if (requested.startsWith("player")) {
    return <PlayerPreview show={shownShow} progress={franchise?.progress ?? previewProgress("ready")} party={requested.replace(/^player-?/u, "").replace(/-leave$/u, "")} />;
  }
  if (requested.startsWith("login-") || requested.startsWith("link")) {
    return <SignInPreview state={requested} />;
  }
  return <ShowPreview show={shownShow} progress={franchise?.progress ?? previewProgress(state)} />;
}

function PreviewPage(): React.JSX.Element {
  if (requested.startsWith("skeleton-")) {
    return <SkeletonPreview page={requested.slice("skeleton-".length)} />;
  }
  if (adminTab !== null) {
    return <AdminPreview tab={adminTab} createdKey={requested.startsWith("admin-agents-created")} />;
  }
  if (profileState) {
    return <ProfilePreview />;
  }
  return homeState === null ? <PagePreview /> : <HomePreview home={homeState} />;
}

createRoot(container).render(
  <StrictMode>
    <QueryClientProvider client={client}>
      <SessionProviders userId={previewUser.id}>
        <PreviewPage />
        {(requested === "admin-users-link" || requested === "admin-users-reset-link") && <SignInPreview state={requested} />}
        {requested.startsWith("match-") && <MatchPreview source={requested === "match-tvmaze" ? "tvmaze" : "anilist"} />}
      </SessionProviders>
    </QueryClientProvider>
  </StrictMode>,
);
