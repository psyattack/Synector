// Serves site/dist/ for a local preview of the built site. No dependency: node:http only.

import { createReadStream } from "node:fs";
import { stat } from "node:fs/promises";
import { createServer } from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";

const DIST_DIR = path.join(path.dirname(fileURLToPath(import.meta.url)), "dist");
const PORT = Number(process.env.PORT ?? 4173);

const CONTENT_TYPES = {
  ".css": "text/css; charset=utf-8",
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".png": "image/png",
  ".svg": "image/svg+xml",
  ".txt": "text/plain; charset=utf-8",
  ".woff2": "font/woff2",
  ".xml": "application/xml; charset=utf-8",
};

async function resolve(urlPath) {
  const decoded = decodeURIComponent(urlPath.split("?")[0]);
  let candidate = path.join(DIST_DIR, decoded);
  if (!candidate.startsWith(DIST_DIR)) return null;
  try {
    const info = await stat(candidate);
    if (info.isDirectory()) candidate = path.join(candidate, "index.html");
    await stat(candidate);
    return candidate;
  } catch {
    return null;
  }
}

createServer(async (request, response) => {
  const file = await resolve(request.url ?? "/");
  const fallback = path.join(DIST_DIR, "404.html");
  const target = file ?? fallback;
  response.statusCode = file ? 200 : 404;
  response.setHeader("Content-Type", CONTENT_TYPES[path.extname(target)] ?? "application/octet-stream");
  createReadStream(target)
    .on("error", () => response.end())
    .pipe(response);
}).listen(PORT, "127.0.0.1", () => {
  console.log(`site: preview on http://127.0.0.1:${PORT}/`);
});
