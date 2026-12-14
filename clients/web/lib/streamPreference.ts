const STREAM_CHOICE_KEY = "nanime-stream-choice-v1";
const CONVERTED_STREAM_KEY = "nanime.converted-stream";

function streamChoiceEnabled(): boolean {
  try {
    return globalThis.localStorage.getItem(STREAM_CHOICE_KEY) === "enabled";
  } catch {
    return false;
  }
}

export function convertedStreamPreferred(): boolean {
  try {
    return streamChoiceEnabled() && globalThis.localStorage.getItem(CONVERTED_STREAM_KEY) === "1";
  } catch {
    return false;
  }
}
