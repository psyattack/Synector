# Synector site

Sources of <https://psyattack.github.io/Synector/>, built and published by
`.github/workflows/pages.yml` on every push to `main` that touches `docs/` or `site/`.

```
build.mjs                  build: renders docs/*.md, fills the shell, writes the sitemap
serve.mjs                  local preview of dist/ (node:http only, no dependency)
package.json               markdown-it and highlight.js, pinned by package-lock.json
templates/docs-page.html   the documentation shell shared by every reference page
public/                    everything published as-is
  index.html               404.html, robots.txt, site.css, styles.css, main.js, release.js
  docs/index.html          documentation hub: hand-written cards, generated chrome
  docs/getting-started.html hand-written guide (steps, callout, code samples)
  docs/docs.css            documentation shell and long-form typography
  docs/docs.js             code copy buttons
  assets/, fonts/          screenshots, logo, icon and the self-hosted typefaces
dist/                      build output, not tracked
```

## How the pages are built

The five reference pages (`rules`, `scripting`, `examples`, `faq`, `architecture`) are rendered from
`docs/*.md` in the repository root on every build. The script adds the GitHub-style heading anchors and
their stable slugs, the "on this page" list, the pager, the breadcrumb, the page metadata and the
source link. **Edit the Markdown, never the generated HTML.**

The hub and `getting-started` are authored by hand in `public/docs/`, but their chrome is generated
too: `{{topnav}}`, `{{sidebar}}`, `{{toolbar}}`, `{{ld_json}}` and, for `getting-started`,
`{{toc}}` are filled from the same navigation and dates. Their "edit source" links point at `main`.

The version and date are deliberately not shown on the pages: the site is rebuilt from `main` on
every change, so a "last updated" stamp would be noise. The build still writes `dateModified` into
the JSON-LD block and `lastmod` into `sitemap.xml` from the last commit of each source file.

Pages that are not in `PAGES` in `build.mjs` are copied untouched; the landing page and the 404 page
fall in that group.

## Local build

Requires Node 20 or newer.

```powershell
cd site
npm ci
npm run build     # writes site/dist
npm run preview   # serves site/dist on http://127.0.0.1:4173/
```

The dates come from `git log`, so a source archive without history falls back to today.

## Publishing

Repository settings, Pages, Source: **GitHub Actions** (not a branch). The workflow builds `site/` and
deploys `site/dist` as a Pages artifact; nothing is committed to a publishing branch any more.

The job requests `pages: write` and `id-token: write` for that deployment only; the repository-wide
default workflow permission stays read-only.
