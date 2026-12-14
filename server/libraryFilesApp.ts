import { Elysia } from "elysia";
import { jsonRequest } from "./requestBody.ts";
import { aniListMediaSchema, mediaEntrySchema, playbackProgressSchema, schema } from "./schemas.ts";
import { handle } from "./server.ts";
import {
  createFolderBodySchema, episodeNamesBodySchema, episodeNamesResultSchema, fileOperationResultSchema, librarySnapshotSchema, moveBodySchema, renameBodySchema, trashBodySchema,
} from "./libraryFilesSchemas.ts";

const catalogQuery = schema.object({ since: schema.optional(schema.string()) });
const catalogMetadata = schema.record(schema.string(), aniListMediaSchema);
const catalogResponse = schema.object({
  revision: schema.string(),
  entries: schema.optional(schema.array(mediaEntrySchema)),
  metadata: schema.optional(catalogMetadata),
  userId: schema.optional(schema.number()),
  progress: schema.optional(schema.array(playbackProgressSchema)),
});

// Schemas give Eden end-to-end types; `handle` still applies origin checks,
// authentication, and the admin boundary before any filesystem access.
export const libraryFilesApp = new Elysia({ name: "library-files" })
  .get("/api/library/catalog", ({ request, server }) => handle(request, server), {
    query: catalogQuery, response: catalogResponse,
  })
  .get("/api/library/files", ({ request, server }) => handle(request, server), {
    response: librarySnapshotSchema,
  })
  .post("/api/library/files/folders", ({ request, server, body }) => handle(jsonRequest(request, body), server), {
    body: createFolderBodySchema, response: fileOperationResultSchema,
  })
  .post("/api/library/files/rename", ({ request, server, body }) => handle(jsonRequest(request, body), server), {
    body: renameBodySchema, response: fileOperationResultSchema,
  })
  .post("/api/library/files/move", ({ request, server, body }) => handle(jsonRequest(request, body), server), {
    body: moveBodySchema, response: fileOperationResultSchema,
  })
  .post("/api/library/files/trash", ({ request, server, body }) => handle(jsonRequest(request, body), server), {
    body: trashBodySchema, response: fileOperationResultSchema,
  })
  .post("/api/library/files/episode-names", ({ request, server, body }) => handle(jsonRequest(request, body), server), {
    body: episodeNamesBodySchema, response: episodeNamesResultSchema,
  })
  .post("/api/library/files/operations/:id/revert", ({ request, server }) => handle(request, server), {
    response: fileOperationResultSchema,
  });
