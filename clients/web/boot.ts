import init, { bindMedia, mediaEvent } from "./generated/nanime.js";
import { mediaHost } from "./media.ts";
import { startup } from "./startup.ts";

function isNotch(pixels: number, ticks: number): boolean {
  // A trackpad can also send large deltas, usually with a 3:1 legacy ratio.
  return ticks > 0 ? ticks % 120 === 0 && ticks !== pixels * 3 : pixels % 100 === 0 || pixels % 120 === 0;
}

// Chromium reports mouse notches in pixels. Rune glides whole lines but applies
// precise pixel input immediately. Leave zoom, sideways and trackpad input alone.
function wheel(event: WheelEvent & { wheelDeltaY?: number }) {
  if (
    event.deltaMode !== WheelEvent.DOM_DELTA_PIXEL || !(event.target instanceof HTMLCanvasElement) ||
    event.ctrlKey || event.metaKey || event.shiftKey || event.altKey || event.deltaX !== 0
  ) {
    return;
  }
  const pixels = Math.abs(event.deltaY);
  if (pixels < 40 || !isNotch(pixels, Math.abs(event.wheelDeltaY ?? 0))) {
    return;
  }
  const lines = Math.round(Math.round(pixels) / 40);
  event.preventDefault();
  event.stopImmediatePropagation();
  event.target.dispatchEvent(new WheelEvent("wheel", {
    bubbles: true,
    cancelable: true,
    clientX: event.clientX,
    clientY: event.clientY,
    deltaMode: WheelEvent.DOM_DELTA_LINE,
    deltaY: Math.sign(event.deltaY) * lines,
  }));
}

async function retireLegacyWorker(): Promise<void> {
  if (!("serviceWorker" in navigator)) {
    return;
  }
  try {
    const registrations = await navigator.serviceWorker.getRegistrations();
    await Promise.all(registrations.map(async (registration) => {
      try {
        await registration.update();
      } catch {
        // Ignore transient update errors while retiring the old service worker.
      }
    }));
  } catch {
    // Ignore when service workers are blocked in this context.
  }
}

globalThis.addEventListener("wheel", wheel, { capture: true, passive: false });

function visibility(): void {
  mediaEvent(JSON.stringify({ hidden: document.hidden }));
}

const fail = startup();
try {
  await init();
  bindMedia(mediaHost(mediaEvent));
  document.addEventListener("visibilitychange", visibility);
  visibility();
  await retireLegacyWorker();
} catch {
  fail();
}
