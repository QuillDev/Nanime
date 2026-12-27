
const __call = (name, args) => sendMessage(name, JSON.stringify(args));

const __log = function (...messages) {
  __call("log", [messages.map((message) => (typeof message === "object" ? JSON.stringify(message) : String(message))).join(" ")]);
};
globalThis.console = { log: __log, warn: __log, error: __log, info: __log, debug: __log };

String.prototype.substringAfter = function (pattern) {
  const index = this.indexOf(pattern);
  return index === -1 ? this.substring(0) : this.substring(index + pattern.length);
};
String.prototype.substringAfterLast = function (pattern) {
  return this.split(pattern).pop();
};
String.prototype.substringBefore = function (pattern) {
  const index = this.indexOf(pattern);
  return index === -1 ? this.substring(0) : this.substring(0, index);
};
String.prototype.substringBeforeLast = function (pattern) {
  const index = this.lastIndexOf(pattern);
  return index === -1 ? this.substring(0) : this.substring(0, index);
};
String.prototype.substringBetween = function (left, right) {
  const index = this.indexOf(left);
  if (index === -1) return "";
  const start = index + left.length;
  const end = this.indexOf(right, start);
  return end === -1 ? "" : this.substring(start, end);
};

class Client {
  constructor(reqcopyWith) {
    this.reqcopyWith = reqcopyWith;
  }
  async request(method, url, headers, body) {
    return JSON.parse(await __call("http", [method, this.reqcopyWith ?? null, url, headers ?? null, body ?? null]));
  }
  head(url, headers) { return this.request("HEAD", url, headers); }
  get(url, headers) { return this.request("GET", url, headers); }
  post(url, headers, body) { return this.request("POST", url, headers, body); }
  // Mangayomi sends these as POST too; extensions written against it expect that.
  put(url, headers, body) { return this.request("POST", url, headers, body); }
  delete(url, headers, body) { return this.request("POST", url, headers, body); }
  patch(url, headers, body) { return this.request("POST", url, headers, body); }
}

class Element {
  constructor(key) { this.key = key; }
  getString(type) { return __call("ele_string", [type, this.key]); }
  get text() { return this.getString("text"); }
  get outerHtml() { return this.getString("outerHtml"); }
  get innerHtml() { return this.getString("innerHtml"); }
  get className() { return this.getString("className"); }
  get localName() { return this.getString("localName"); }
  get namespaceUri() { return this.getString("namespaceUri"); }
  get getSrc() { return this.getString("getSrc"); }
  get getImg() { return this.getString("getImg"); }
  get getHref() { return this.getString("getHref"); }
  get getDataSrc() { return this.getString("getDataSrc"); }
  get previousElementSibling() { return new Element(__call("ele_sibling", ["previous", this.key])); }
  get nextElementSibling() { return new Element(__call("ele_sibling", ["next", this.key])); }
  getElementsListBy(type, name) {
    return JSON.parse(__call("ele_list", [type, name || "", this.key])).map((key) => new Element(key));
  }
  get children() { return this.getElementsListBy("children"); }
  getElementsByTagName(name) { return this.getElementsListBy("tag", name); }
  getElementsByClassName(name) { return this.getElementsListBy("class", name); }
  selectFirst(selector) { return new Element(__call("ele_select_first", [selector, this.key])); }
  select(selector) { return JSON.parse(__call("ele_select", [selector, this.key])).map((key) => new Element(key)); }
  attr(name) { return __call("ele_attr", [name, this.key]); }
  hasAttr(name) { return __call("ele_has_attr", [name, this.key]); }
  xpath() { return []; }
  xpathFirst() { return ""; }
}

class Document {
  constructor(html) { this.key = __call("doc_parse", [String(html ?? "")]); }
  getElement(type) { return new Element(__call("doc_element", [type, this.key])); }
  get body() { return this.getElement("body"); }
  get documentElement() { return this.getElement("documentElement"); }
  get head() { return this.getElement("head"); }
  get parent() { return this.getElement("parent"); }
  getString(type) { return __call("ele_string", [type, this.key]); }
  get text() { return this.getString("text"); }
  get outerHtml() { return this.getString("outerHtml"); }
  selectFirst(selector) { return new Element(__call("ele_select_first", [selector, this.key])); }
  select(selector) { return JSON.parse(__call("ele_select", [selector, this.key])).map((key) => new Element(key)); }
  getElementsListBy(type, name) {
    return JSON.parse(__call("ele_list", [type, name || "", this.key])).map((key) => new Element(key));
  }
  get children() { return this.getElementsListBy("children"); }
  getElementsByTagName(name) { return this.getElementsListBy("tag", name); }
  getElementsByClassName(name) { return this.getElementsListBy("class", name); }
  getElementById(id) { return new Element(__call("doc_by_id", [id, this.key])); }
  attr(name) { return __call("ele_attr", [name, this.key]); }
  hasAttr(name) { return __call("ele_has_attr", [name, this.key]); }
  xpath() { return []; }
  xpathFirst() { return ""; }
}

class SharedPreferences {
  get(key) { return JSON.parse(__call("pref_get", [key])); }
  getString(key, defaultValue) { return __call("pref_get_string", [key, defaultValue ?? ""]); }
  setString(key, value) { return __call("pref_set_string", [key, String(value)]); }
}

function cryptoHandler(text, iv, secretKeyString, encrypt) { return __call("crypto_cbc", [text, iv, secretKeyString, Boolean(encrypt)]); }
function encryptAESCryptoJS(plainText, passphrase) { return __call("crypto_aes_encrypt", [plainText, passphrase]); }
function decryptAESCryptoJS(encrypted, passphrase) { return __call("crypto_aes_decrypt", [encrypted, passphrase]); }
function decryptAESGCM(encrypted, keyHex, ivHex, tagHex = "") { return __call("crypto_gcm", [encrypted, keyHex, ivHex, tagHex]); }
function unpackJs(packed) { return __call("unpack", [packed]); }
function unpackJsAndCombine(script) { return __call("unpack", [script]); }
function parseDates(values, dateFormat, dateFormatLocale) { return JSON.parse(__call("parse_dates", [values, dateFormat ?? "", dateFormatLocale ?? ""])); }
async function createHlsProxyUrl(url) { return url; }
async function evaluateJavascriptViaWebview() { throw new Error("This source needs a web browser, which Nanime doesn't run"); }

/** The plugin's default filters, as Mangayomi passes them to search; none when it declares none. */
function __filters() {
  try {
    return extention.getFilterList() ?? [];
  } catch {
    return [];
  }
}

class MProvider {
  get source() { return __source; }
  get supportsLatest() { return true; }
  getHeaders() { return {}; }
  async getPopular() { throw new Error("getPopular not implemented"); }
  async getLatestUpdates() { throw new Error("getLatestUpdates not implemented"); }
  async search() { throw new Error("search not implemented"); }
  async getDetail() { throw new Error("getDetail not implemented"); }
  async getVideoList() { throw new Error("getVideoList not implemented"); }
  getFilterList() { return []; }
  getSourcePreferences() { return []; }
}

function __video(url, quality, headers, subtitles) {
  return { url: url, originalUrl: url, quality: quality, headers: headers || {}, subtitles: subtitles || [] };
}

function __host(url) {
  return url.substringAfter("://").substringBefore("/");
}

function __resolve(base, relative) {
  if (/^https?:/.test(relative)) return relative;
  if (relative.startsWith("/")) return base.substring(0, base.indexOf("/", 8)) + relative;
  return base.substring(0, base.lastIndexOf("/") + 1) + relative;
}

/** One video per variant of an HLS master playlist; the playlist itself when it has no variants. */
async function __hlsVariants(masterUrl, name, headers, subtitles) {
  const res = await new Client().get(masterUrl, headers);
  const parts = res.body.split("#EXT-X-STREAM-INF").slice(1);
  if (parts.length === 0) return [__video(masterUrl, name, headers, subtitles)];
  return parts.map((part) => {
    const height = part.substringAfter("RESOLUTION=").substringAfter("x").substringBefore(",").substringBefore("\n").trim();
    const line = part.substringAfter("\n").substringBefore("\n").trim();
    return __video(__resolve(masterUrl, line), name + " - " + height + "p", headers, subtitles);
  });
}

function __script(html, needle) {
  return new Document(html).select("script").map((script) => script.text).find((text) => text.includes(needle)) || "";
}

async function __safely(extract) {
  try {
    return await extract();
  } catch (_) {
    return [];
  }
}

function sibnetExtractor(url, prefix) {
  return __safely(async () => {
    const res = await new Client().get(url);
    if (res.statusCode !== 200) return [];
    const slug = res.body.substringAfter("player.src").substringAfter("src:").substringAfter('"').substringBefore('"');
    const video = slug.includes("http") ? slug : "https://" + __host(url) + slug;
    return [__video(video, (prefix || "") + " - Sibnet", { Referer: url })];
  });
}

function myTvExtractor(url) {
  return __safely(async () => {
    const script = __script((await new Client().get(url)).body, 'CreatePlayer("v');
    if (script === "") return [];
    const video = decodeURIComponent(script.substringAfter('"v=').substringBefore("\\u0026tp=video"));
    return [__video(video, video.includes("https:") ? "Mytv" : "Stream")];
  });
}

function okruExtractor(url) {
  return __safely(async () => {
    const options = new Document((await new Client().get(url)).body).selectFirst("div[data-options]").attr("data-options");
    if (!options.includes("ondemandHls")) return [];
    const playlist = JSON.parse(JSON.parse(options).flashvars.metadata).ondemandHls;
    return __hlsVariants(playlist, "Okru", {});
  });
}

function vidBomExtractor(url) {
  return __safely(async () => {
    const script = __script((await new Client().get(url)).body, "sources");
    const data = script.substringAfter("sources: [").substringBefore("],");
    return data.split('file:"').slice(1).map((source) => {
      const label = source.substringAfter('label:"').substringBefore('"');
      return __video(source.substringBefore('"'), label.length > 6 ? "Vidshare - 480p" : "Vidbom - " + label);
    });
  });
}

function yourUploadExtractor(url, headers, name, prefix) {
  return __safely(async () => {
    const withReferer = Object.assign({}, headers || {}, { referer: "https://www.yourupload.com/" });
    const script = __script((await new Client().get(url, withReferer)).body, "jwplayerOptions");
    if (script === "") return [];
    return [__video(script.substringAfter("file: '").substringBefore("',"), (prefix || "") + (name || "YourUpload"), withReferer)];
  });
}

function streamTapeExtractor(url, quality) {
  return __safely(async () => {
    const embed = url.startsWith("https://streamtape.com/e/") ? url : "https://streamtape.com/e/" + url.split("/")[4];
    const target = "document.getElementById('robotlink')";
    const script = __script((await new Client().get(embed)).body, target);
    if (script === "") return [];
    const tail = script.split(target + ".innerHTML = '").pop();
    const video = "https:" + tail.substringBefore("'") + tail.substringAfter("+ ('xcd").substringBefore("'");
    return [__video(video, quality || "StreamTape")];
  });
}

function doodExtractor(url, quality) {
  return __safely(async () => {
    const client = new Client();
    const res = await client.get(url);
    const page = res.request && res.request.url ? res.request.url : url;
    if (!res.body.includes("'/pass_md5/")) return [];
    const host = __host(page);
    const md5 = res.body.substringAfter("'/pass_md5/").substringBefore("',");
    const start = (await client.get("https://" + host + "/pass_md5/" + md5, { Referer: page })).body;
    const letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let random = "";
    for (let i = 0; i < 10; i++) random += letters[Math.floor(Math.random() * letters.length)];
    const video = start + random + "?token=" + md5.substring(md5.lastIndexOf("/") + 1) + "&expiry=" + Date.now();
    return [__video(video, quality || "Doodstream mirror", { Referer: "https://" + host + "/" })];
  });
}

function mp4UploadExtractor(url, headers, prefix, suffix) {
  return __safely(async () => {
    const withReferer = Object.assign({}, headers || {}, { referer: "https://mp4upload.com/" });
    const html = (await new Client().get(url, withReferer)).body;
    const packed = __script(html, "p,a,c,k,e,d");
    const script = packed !== "" ? unpackJs(packed) : __script(html, "player.src");
    if (script === "") return [];
    const video = script.substringAfter(".src(").substringBefore(")").substringAfter("src:").substringAfter('"').substringBefore('"');
    const height = (/\WHEIGHT=(\d+)/.exec(script) || [])[1] || "Unknown resolution";
    return [__video(video, ((prefix || "") + " Mp4Upload - " + height + "p " + (suffix || "")).trim(), withReferer)];
  });
}

function streamWishExtractor(url, prefix) {
  return __safely(async () => {
    const script = __script((await new Client().get(url)).body, "m3u8");
    if (script === "") return [];
    const plain = script.includes("function(p,a,c") ? unpackJs(script) : script;
    const master = plain.substringAfter("source").substringAfter('file:"').substringBefore('"');
    if (master === "") return [];
    const headers = { Accept: "*/*", Origin: "https://" + __host(url), Referer: "https://" + __host(url) + "/" };
    return __hlsVariants(master, prefix || "StreamWish", headers);
  });
}

function filemoonExtractor(url, prefix, suffix) {
  return __safely(async () => {
    const headers = { Referer: url, Origin: "https://" + __host(url) };
    const unpacked = unpackJs(__script((await new Client().get(url)).body, "eval"));
    const master = unpacked.substringAfter('{file:"').substringBefore('"}');
    if (master === "" || master === unpacked) return [];
    const subtitleUrl = unpacked.includes("fetch('") ? unpacked.substringAfter("fetch('").substringBefore("').") : "";
    let subtitles = [];
    if (subtitleUrl !== "") {
      try {
        subtitles = JSON.parse((await new Client().get(subtitleUrl, headers)).body).map((item) => ({ file: item.file, label: item.label }));
      } catch (_) {
        subtitles = [];
      }
    }
    return __hlsVariants(master, ((prefix || "Filemoon") + " " + (suffix || "")).trim(), headers, subtitles);
  });
}

function sendVidExtractor(url, headers, prefix) {
  return __safely(async () => {
    const master = new Document((await new Client().get(url)).body).selectFirst("source#video_source").attr("src");
    if (master === "") return [];
    const extra = typeof headers === "string" ? JSON.parse(headers || "{}") : headers || {};
    const withOrigin = Object.assign({}, extra, { Accept: "*/*", Origin: "https://" + __host(url), Referer: "https://" + __host(url) + "/" });
    return __hlsVariants(master, (prefix ? prefix + " - " : "") + "Sendvid", withOrigin);
  });
}

function voeExtractor(url, prefix) {
  return __safely(async () => {
    const client = new Client();
    let page = url;
    let html = (await client.get(page)).body;
    const redirect = new Document(html).selectFirst("script").text;
    if (redirect.includes("if (typeof localStorage !== 'undefined')")) {
      page = redirect.substringAfter("window.location.href = '").substringBefore("';");
      html = (await client.get(page)).body;
    }
    const playlist = await __voePlaylist(html, page) || __voeLegacy(html);
    return playlist ? __hlsVariants(playlist, (prefix || "") + "Voe", {}) : [];
  });
}

/** Current VOE pages: a JSON payload decoded with ROT13, a marker table from the loader script, and two base64 rounds. */
async function __voePlaylist(html, page) {
  const doc = new Document(html);
  const payload = doc.selectFirst('script[type="application/json"]').text;
  const loader = doc.selectFirst('script[type="application/json"] + script[src]').attr("src");
  if (payload === "" || loader === "") return null;
  const first = JSON.parse(payload)[0];
  if (typeof first !== "string") return null;
  const script = (await new Client().get(__resolve(page, loader))).body;
  const table = /\[(?:'\W{2}'\s*(?:,\s*|\])){1,9}/.exec(script);
  if (!table) return null;
  let encoded = first.replace(/[a-zA-Z]/g, (letter) => {
    const base = letter <= "Z" ? 65 : 97;
    return String.fromCharCode(((letter.charCodeAt(0) - base + 13) % 26) + base);
  });
  for (const marker of (table[0].match(/'([^']+)'/g) || []).map((m) => m.slice(1, -1))) encoded = encoded.split(marker).join("");
  const shifted = __call("base64_decode", [encoded]);
  const reversed = shifted.split("").map((c) => String.fromCharCode(c.charCodeAt(0) - 3)).reverse().join("");
  const decoded = JSON.parse(__call("base64_decode", [reversed]));
  return decoded.source || decoded.file || decoded.direct_access_url || null;
}

/** Older VOE pages carried the playlist in an inline script. */
function __voeLegacy(html) {
  const script = new Document(html).select("script").map((s) => s.text).find((t) => t.includes("sources") || t.includes("wc0")) || "";
  if (script.includes("sources")) {
    const link = script.substringAfter("hls': '").substringBefore("'");
    return /^https?:\/\//.test(link) ? link : __call("base64_decode", [link]);
  }
  const encoded = /'.*'/.exec(script);
  return encoded ? JSON.parse(__call("base64_decode", [encoded[0].slice(1, -1)])).file : null;
}

function streamlareExtractor(url, prefix, suffix) {
  return __safely(async () => {
    const name = ((prefix ? prefix + " " : "") + "Streamlare" + (suffix ? " " + suffix : ""));
    const answer = (await new Client().post("https://slwatch.co/api/video/stream/get", { "Content-Type": "application/json" }, JSON.stringify({ id: url.split("/").pop() }))).body;
    if (answer.substringAfter('"type":"').substringBefore('"') === "hls") {
      return __hlsVariants(answer.substringAfter('"file":"').substringBefore('"').split("\\/").join("/"), name, {});
    }
    const videos = [];
    for (const part of answer.split('"label":"').slice(1)) {
      const res = await new Client().post(part.substringAfter('"file":"').substringBefore('",').split("\\").join(""));
      videos.push(__video(res.request.url, name + ":" + part.substringBefore('",')));
    }
    return videos;
  });
}

for (const name of ["quarkVideosExtractor", "ucVideosExtractor", "quarkFilesExtractor", "ucFilesExtractor", "gogoCdnExtractor"]) {
  globalThis[name] = async () => [];
}
