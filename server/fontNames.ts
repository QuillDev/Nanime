/** The names a font answers to: family, full, PostScript and typographic family. */
const NAME_IDS = new Set([1, 4, 6, 16]);

function tag(view: DataView, at: number): string {
  return String.fromCodePoint(view.getUint8(at), view.getUint8(at + 1), view.getUint8(at + 2), view.getUint8(at + 3));
}

function decodeName(view: DataView, record: number, strings: number): string {
  const bytes = new Uint8Array(view.buffer, view.byteOffset + strings + view.getUint16(record + 10), view.getUint16(record + 8));
  // Only the old Macintosh platform stores single bytes. The others use UTF-16BE.
  return new TextDecoder(view.getUint16(record) === 1 ? "macintosh" : "utf-16be").decode(bytes);
}

function tableNames(view: DataView, table: number): readonly string[] {
  const strings = table + view.getUint16(table + 4);
  const names: string[] = [];
  for (let index = 0; index < view.getUint16(table + 2); index += 1) {
    const record = table + 6 + index * 12;
    if (NAME_IDS.has(view.getUint16(record + 6))) {
      names.push(decodeName(view, record, strings).trim().toLowerCase());
    }
  }
  return names;
}

function faceNames(view: DataView, face: number): readonly string[] {
  for (let index = 0; index < view.getUint16(face + 4); index += 1) {
    const record = face + 12 + index * 16;
    if (tag(view, record) === "name") {
      return tableNames(view, view.getUint32(record + 8));
    }
  }
  return [];
}

/** Lowercase names from a TrueType, OpenType or collection file, or nothing when it isn't a font. */
export function fontNames(bytes: Uint8Array): ReadonlySet<string> {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  try {
    if (tag(view, 0) !== "ttcf") {
      return new Set(faceNames(view, 0));
    }
    const faces = Array.from({ length: view.getUint32(8) }, (_face, index) => view.getUint32(12 + index * 4));
    return new Set(faces.flatMap((face) => faceNames(view, face)));
  } catch (error) {
    if (error instanceof RangeError) {
      return new Set();
    }
    throw error;
  }
}
