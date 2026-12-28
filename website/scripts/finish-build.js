// Cloudflare Pages answers unknown addresses with a top-level 404.html.
import { renameSync, rmSync } from "node:fs";

const out = new URL("../build/client/", import.meta.url);
renameSync(new URL("404/index.html", out), new URL("404.html", out));
rmSync(new URL("404/", out), { recursive: true });
// Written for single-page hosting, which this site doesn't use.
rmSync(new URL("__spa-fallback.html", out), { force: true });
