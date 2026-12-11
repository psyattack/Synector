// Builds the published Synector site into site/dist/.
//
// The Markdown documents in docs/ are the single source for the reference pages; the hand-written
// pages in site/public/ supply the landing page, the documentation hub and the site chrome. This
// script renders the Markdown, fills the shared page template and writes the sitemap, so the site
// never carries a hand-maintained copy of the documentation.

import { execFileSync } from "node:child_process";
import { cp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

import MarkdownIt from "markdown-it";
import hljs from "highlight.js/lib/core";
import jsonGrammar from "highlight.js/lib/languages/json";
import markdownGrammar from "highlight.js/lib/languages/markdown";
import powershellGrammar from "highlight.js/lib/languages/powershell";

const SITE_DIR = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(SITE_DIR, "..");
const DOCS_DIR = path.join(REPO_ROOT, "docs");
const PUBLIC_DIR = path.join(SITE_DIR, "public");
const DIST_DIR = path.join(SITE_DIR, "dist");
const TEMPLATES_DIR = path.join(SITE_DIR, "templates");

const SITE_URL = "https://psyattack.github.io/Synector";
const REPO_URL = "https://github.com/psyattack/Synector";
const REPO_BRANCH = "main";

// Documentation sections, in reading order. `navId` marks the top navigation entry that lights up
// on the page; pages without one leave the top navigation neutral.
const TOP_NAV = [
  { navId: "index", href: "index.html", label: "Overview" },
  { navId: "getting-started", href: "getting-started.html", label: "Start" },
  { navId: "rules", href: "rules.html", label: "Rules" },
  { navId: "scripting", href: "scripting.html", label: "Scripting" },
  { navId: "faq", href: "faq.html", label: "FAQ" },
];

const SIDEBAR_GROUPS = [
  {
    title: "Start",
    links: [
      { navId: "index", href: "index.html", label: "Overview" },
      { navId: "getting-started", href: "getting-started.html", label: "Getting started" },
    ],
  },
  {
    title: "Guides",
    links: [
      { navId: "rules", href: "rules.html", label: "Rules and CLI" },
      { navId: "scripting", href: "scripting.html", label: "Lua scripting" },
      { navId: "examples", href: "examples.html", label: "Rule examples" },
      { navId: "faq", href: "faq.html", label: "FAQ" },
    ],
  },
  {
    title: "Internals",
    links: [{ navId: "architecture", href: "architecture.html", label: "Architecture" }],
  },
];

const SIDEBAR_REPOSITORY = [
  { href: `${REPO_URL}/blob/${REPO_BRANCH}/CHANGELOG.md`, label: "Changelog" },
  { href: `${REPO_URL}/blob/${REPO_BRANCH}/CONTRIBUTING.md`, label: "Contributing" },
  { href: `${REPO_URL}/blob/${REPO_BRANCH}/SECURITY.md`, label: "Security" },
  { href: `${REPO_URL}/blob/${REPO_BRANCH}/LICENSE`, label: "License" },
  { href: `${REPO_URL}/blob/${REPO_BRANCH}/THIRD_PARTY_NOTICES.md`, label: "Third-party notices" },
];

// Every documentation page, in pager order. `tocDepth` is how many heading levels the "on this
// page" list shows: the FAQ already opens with its own grouped contents, so it stops at sections.
const PAGES = [
  {
    navId: "index",
    slug: "index",
    handwritten: true,
    file: "index.html",
    label: "Overview",
    breadcrumb: null,
    wide: true,
    tocDepth: 0,
    headline: "Documentation",
    description:
      "Synector documentation: installation, the rule builder, JSON rules and the CLI, Lua scripting, examples, troubleshooting and architecture.",
    sitemapPriority: "0.9",
  },
  {
    navId: "getting-started",
    slug: "getting-started",
    handwritten: true,
    file: "getting-started.html",
    label: "Getting started",
    breadcrumb: "Getting started",
    tocDepth: 2,
    headline: "Getting started",
    description: "Install Synector on Windows, launch it, build the first rule and find the configuration files.",
    sitemapPriority: "0.9",
  },
  {
    navId: "rules",
    slug: "rules",
    label: "Rules and CLI",
    breadcrumb: "Rules and CLI",
    source: "RULE_AUTHORING.md",
    title: "Rules and CLI - Synector documentation",
    headline: "Rule authoring from the command line",
    description:
      "The Synector rule format, trigger entries, actions, quotas, rule-to-rule control, webhooks, validation, share codes and the command-line tool.",
    tocDepth: 3,
    sitemapPriority: "0.8",
  },
  {
    navId: "scripting",
    slug: "scripting",
    label: "Lua scripting",
    breadcrumb: "Lua scripting",
    source: "SCRIPTING.md",
    title: "Lua scripting - Synector documentation",
    headline: "Lua scripting",
    description: "The Lua runtime, the syn API, context tokens, output and error handling in Synector.",
    tocDepth: 3,
    sitemapPriority: "0.7",
  },
  {
    navId: "examples",
    slug: "examples",
    label: "Rule examples",
    breadcrumb: "Rule examples",
    source: "EXAMPLES.md",
    title: "Rule examples - Synector documentation",
    headline: "Rule examples",
    description: "Complete, ready-to-apply Synector rule recipes.",
    tocDepth: 3,
    sitemapPriority: "0.7",
  },
  {
    navId: "faq",
    slug: "faq",
    label: "FAQ and troubleshooting",
    breadcrumb: "FAQ and troubleshooting",
    source: "FAQ.md",
    title: "FAQ and troubleshooting - Synector documentation",
    headline: "FAQ and troubleshooting",
    description: "Answers to common Synector questions: elevation, updates, logs, rules, overlays, macros and recovery.",
    tocDepth: 2,
    sitemapPriority: "0.7",
  },
  {
    navId: "architecture",
    slug: "architecture",
    label: "Architecture",
    breadcrumb: "Architecture",
    source: "ARCHITECTURE.md",
    title: "Architecture - Synector documentation",
    headline: "Synector Architecture",
    description:
      "How Synector is built: two tiers, data flow, rule engine, event sources, overlays, input simulation and updates.",
    tocDepth: 3,
    sitemapPriority: "0.6",
  },
];

// Document links inside docs/*.md, rewritten to the published pages instead of the repository.
// Anything else that ends in `.md` becomes a GitHub blob link, so no published page sends the reader
// to a raw Markdown file.
const PAGE_BY_REPO_PATH = new Map([
  ["docs/README.md", "index.html"],
  ["docs/RULE_AUTHORING.md", "rules.html"],
  ["docs/SCRIPTING.md", "scripting.html"],
  ["docs/EXAMPLES.md", "examples.html"],
  ["docs/FAQ.md", "faq.html"],
  ["docs/ARCHITECTURE.md", "architecture.html"],
]);

// ── helpers ────────────────────────────────────────────────────────────────────────────────────

function escapeHtml(value) {
  return String(value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function gitDate(repoPath) {
  try {
    const date = execFileSync("git", ["-C", REPO_ROOT, "log", "-1", "--format=%cs", "--", repoPath], {
      encoding: "utf8",
      stdio: ["ignore", "pipe", "ignore"],
    }).trim();
    if (/^\d{4}-\d{2}-\d{2}$/.test(date)) return date;
  } catch {
    // A source archive without history falls back to today's date.
  }
  return new Date().toISOString().slice(0, 10);
}

function humanDate(isoDate) {
  return new Intl.DateTimeFormat("en-GB", {
    day: "numeric",
    month: "long",
    year: "numeric",
    timeZone: "UTC",
  }).format(new Date(`${isoDate}T00:00:00Z`));
}

function laterDate(left, right) {
  return left > right ? left : right;
}

// GitHub's heading slugger: lowercase, drop punctuation, turn every space into a hyphen. Runs of
// spaces stay runs of hyphens, which is why "A save failed — is my edit lost?" becomes
// "a-save-failed--is-my-edit-lost".
function slugify(text) {
  return text
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s_-]/gu, "")
    .replace(/ /g, "-");
}

function plainText(inlineToken) {
  if (!inlineToken || !Array.isArray(inlineToken.children)) return "";
  return inlineToken.children
    .filter((child) => child.type === "text" || child.type === "code_inline")
    .map((child) => child.content)
    .join("");
}

// ── Markdown renderer ──────────────────────────────────────────────────────────────────────────

hljs.registerLanguage("json", jsonGrammar);
hljs.registerLanguage("powershell", powershellGrammar);
hljs.registerLanguage("markdown", markdownGrammar);

const LANGUAGE_ALIASES = {
  ps1: "powershell",
  pwsh: "powershell",
  md: "markdown",
};

const md = new MarkdownIt({ html: true, linkify: false, typographer: false });

md.core.ruler.push("synector_heading_ids", (state) => {
  const seen = new Map();
  for (let index = 0; index < state.tokens.length; index += 1) {
    const token = state.tokens[index];
    if (token.type !== "heading_open") continue;
    const text = plainText(state.tokens[index + 1]);
    const base = slugify(text);
    const repeats = seen.get(base) ?? 0;
    seen.set(base, repeats + 1);
    const slug = repeats === 0 ? base : `${base}-${repeats}`;
    token.meta = { slug, text };
    const close = state.tokens[index + 2];
    if (close && close.type === "heading_close") close.meta = token.meta;
  }
});

md.renderer.rules.heading_open = (tokens, idx) => {
  const token = tokens[idx];
  return `<div class="markdown-heading"><${token.tag} class="heading-element">`;
};

md.renderer.rules.heading_close = (tokens, idx) => {
  const token = tokens[idx];
  const { slug, text } = token.meta;
  const label = escapeHtml(`Permalink: ${text}`);
  return (
    `</${token.tag}><a id="${slug}" class="anchor" aria-label="${label}" href="#${slug}">` +
    `<span aria-hidden="true" class="octicon octicon-link"></span></a></div>\n`
  );
};

md.renderer.rules.table_open = () => '<div class="table-wrap"><table>\n';
md.renderer.rules.table_close = () => "</table></div>\n";

md.renderer.rules.fence = (tokens, idx) => {
  const token = tokens[idx];
  const info = token.info ? md.utils.unescapeAll(token.info).trim() : "";
  const declared = info.split(/\s+/)[0];
  const code = token.content.replace(/\n$/, "");
  if (!declared) return `<pre><code>${escapeHtml(code)}</code></pre>\n`;
  const language = LANGUAGE_ALIASES[declared] ?? declared;
  if (!hljs.getLanguage(language)) {
    return `<pre><code class="language-${escapeHtml(declared)}">${escapeHtml(code)}</code></pre>\n`;
  }
  const highlighted = hljs.highlight(code, { language, ignoreIllegals: true }).value;
  return `<div class="highlight highlight-source-${language}"><pre>${highlighted}</pre></div>\n`;
};

function rewriteLink(href) {
  if (!href || href.startsWith("#") || href.startsWith("/") || /^[a-z][a-z0-9+.-]*:/i.test(href)) {
    return href;
  }
  const hashIndex = href.indexOf("#");
  const target = hashIndex === -1 ? href : href.slice(0, hashIndex);
  const hash = hashIndex === -1 ? "" : href.slice(hashIndex);
  if (!target.endsWith(".md")) return href;

  const repoPath = path.posix.normalize(path.posix.join("docs", target));
  const page = PAGE_BY_REPO_PATH.get(repoPath);
  if (page) return `${page}${hash}`;

  return `${REPO_URL}/blob/${REPO_BRANCH}/${repoPath}${hash}`;
}

md.renderer.rules.link_open = (tokens, idx, options, env, self) => {
  const token = tokens[idx];
  token.attrSet("href", rewriteLink(token.attrGet("href")));
  return self.renderToken(tokens, idx, options);
};

// ── chrome ─────────────────────────────────────────────────────────────────────────────────────

function renderTopNav(activeId) {
  const links = TOP_NAV.map((link) => {
    const active = link.navId === activeId ? ' class="is-active"' : "";
    return `<a${active} href="${link.href}">${link.label}</a>`;
  }).join("");
  return `<nav class="docs-topnav" aria-label="Documentation sections">${links}</nav>`;
}

function renderSidebar(activeId) {
  const groups = SIDEBAR_GROUPS.map((group) => {
    const links = group.links
      .map((link) => {
        const active = link.navId === activeId ? ' class="docs-side-link is-active"' : ' class="docs-side-link"';
        return `<a${active} href="${link.href}">${link.label}</a>`;
      })
      .join("\n");
    return `<div class="docs-side-group">\n<p class="docs-side-title">${group.title}</p>\n${links}\n</div>`;
  }).join("\n");

  const repository = SIDEBAR_REPOSITORY.map(
    (link) =>
      `<a class="docs-side-link" href="${link.href}" target="_blank" rel="noopener">${link.label} ` +
      `<span class="ext" aria-hidden="true">↗</span></a>`,
  ).join("\n");

  return `${groups}\n<div class="docs-side-group">\n<p class="docs-side-title">Repository</p>\n${repository}\n</div>`;
}

function renderBreadcrumb(page) {
  const home = 'href="index.html">Docs</a>';
  return page.breadcrumb === null
    ? `<div class="docs-breadcrumb"><a ${home}</div>`
    : `<div class="docs-breadcrumb"><a ${home} / <span>${page.breadcrumb}</span></div>`;
}

function renderToolbar(editHref) {
  return [
    '      <div class="docs-toolbar">',
    '        <span class="docs-en">English</span>',
    `        <a class="docs-edit" href="${editHref}">Edit source <span class="ext" aria-hidden="true">↗</span></a>`,
    "      </div>",
  ].join("\n");
}

function renderPager(page) {
  const position = PAGES.findIndex((candidate) => candidate.slug === page.slug);
  const previous = position > 0 ? PAGES[position - 1] : null;
  const next = position >= 0 && position < PAGES.length - 1 ? PAGES[position + 1] : null;
  if (!previous && !next) return "";

  const entries = [];
  if (previous) {
    entries.push(
      `<a class="prev" href="${previous.slug === "index" ? "index.html" : `${previous.slug}.html`}">` +
        `<span>Previous</span><strong>${previous.label}</strong></a>`,
    );
  }
  if (next) {
    entries.push(
      `<a class="next" href="${next.slug === "index" ? "index.html" : `${next.slug}.html`}">` +
        `<span>Next</span><strong>${next.label}</strong></a>`,
    );
  }
  return `<nav class="docs-pager" aria-label="Documentation pages">\n${entries.join("\n")}\n</nav>`;
}

function renderToc(entries) {
  if (entries.length === 0) return "";
  const items = entries
    .map((entry) => {
      const className = entry.level === 3 ? ' class="is-sub"' : "";
      return `<li${className}><a href="#${entry.slug}">${escapeHtml(entry.text)}</a></li>`;
    })
    .join("\n");
  return `<nav class="docs-toc" aria-label="On this page">\n<p class="docs-toc-title">On this page</p>\n<ul>\n${items}\n</ul>\n</nav>`;
}

function renderJsonLd(page, canonical, isoDate) {
  return JSON.stringify({
    "@context": "https://schema.org",
    "@type": "TechArticle",
    headline: page.headline,
    description: page.description,
    url: canonical,
    dateModified: isoDate,
    isPartOf: { "@type": "WebSite", name: "Synector", url: `${SITE_URL}/` },
  }).replace(/":/g, '": ').replace(/,"/g, ', "');
}

function canonicalFor(page) {
  return page.slug === "index" ? `${SITE_URL}/docs/` : `${SITE_URL}/docs/${page.slug}.html`;
}

function fillTemplate(template, values) {
  return template.replace(/\{\{([a-z_]+)\}\}/g, (whole, key) => (key in values ? values[key] : whole));
}

// Headings of a hand-written page, so its "on this page" list is generated from the article too.
function headingsFromHtml(article, depth) {
  const entries = [];
  const pattern = /<h([23])(?: id="([^"]+)")?[^>]*>([\s\S]*?)<\/h\1>/g;
  for (const match of article.matchAll(pattern)) {
    const level = Number(match[1]);
    if (level > depth) continue;
    const id = match[2];
    if (!id) continue;
    const text = match[3].replace(/<[^>]+>/g, "").trim();
    entries.push({ level, slug: id, text });
  }
  return entries;
}

// ── build ─────────────────────────────────────────────────────────────────────────────────────

async function build() {
  const template = await readFile(path.join(TEMPLATES_DIR, "docs-page.html"), "utf8");

  const dates = new Map();
  for (const page of PAGES) {
    dates.set(page.slug, gitDate(page.handwritten ? `site/public/docs/${page.file}` : `docs/${page.source}`));
  }
  const hubDate = laterDate(
    dates.get("index"),
    PAGES.filter((page) => page.source).reduce((latest, page) => laterDate(latest, dates.get(page.slug)), "0000-00-00"),
  );
  dates.set("index", hubDate);

  await rm(DIST_DIR, { recursive: true, force: true });
  await mkdir(DIST_DIR, { recursive: true });
  await cp(PUBLIC_DIR, DIST_DIR, { recursive: true });

  // The hand-written pages share the chrome; only their article bodies are authored by hand.
  for (const page of PAGES.filter((candidate) => candidate.handwritten)) {
    const file = path.join(DIST_DIR, "docs", page.file);
    const html = await readFile(file, "utf8");
    const article = (html.match(/<article class="docs-article">([\s\S]*?)<\/article>/) ?? [, ""])[1];
    await mkdir(path.dirname(file), { recursive: true });
    await writeFile(
      file,
      fillTemplate(html, {
        topnav: renderTopNav(page.navId),
        sidebar: renderSidebar(page.navId),
        toolbar: renderToolbar(`${REPO_URL}/blob/${REPO_BRANCH}/site/public/docs/${page.file}`),
        ld_json: renderJsonLd(page, canonicalFor(page), dates.get(page.slug)),
        toc: renderToc(headingsFromHtml(article, page.tocDepth)),
      }),
    );
  }

  // The reference pages are rendered from docs/*.md on every build.
  for (const page of PAGES.filter((candidate) => candidate.source)) {
    const source = await readFile(path.join(DOCS_DIR, page.source), "utf8");
    const tokens = md.parse(source, {});
    const article = md.renderer.render(tokens, md.options, {});
    const toc = tokens
      .map((token, index) => {
        if (token.type !== "heading_open") return null;
        const level = Number(token.tag.slice(1));
        if (level < 2 || level > page.tocDepth) return null;
        const meta = token.meta ?? {};
        return { level, slug: meta.slug, text: meta.text };
      })
      .filter(Boolean);

    const canonical = canonicalFor(page);
    const html = fillTemplate(template, {
      page_title: page.title,
      description: page.description,
      canonical,
      ld_json: renderJsonLd(page, canonical, dates.get(page.slug)),
      topnav: renderTopNav(page.navId),
      sidebar: renderSidebar(page.navId),
      breadcrumb: renderBreadcrumb(page),
      toolbar: renderToolbar(`${REPO_URL}/blob/${REPO_BRANCH}/docs/${page.source}`),
      article: article.trimEnd(),
      pager: renderPager(page),
      toc: renderToc(toc),
    });

    const file = path.join(DIST_DIR, "docs", `${page.slug}.html`);
    await mkdir(path.dirname(file), { recursive: true });
    await writeFile(file, html);
  }

  const sitemapEntries = [
    {
      location: `${SITE_URL}/`,
      lastmod: gitDate("site/public/index.html"),
      priority: "1.0",
    },
    {
      location: `${SITE_URL}/docs/`,
      lastmod: hubDate,
      priority: "0.9",
    },
    ...PAGES.filter((page) => page.slug !== "index").map((page) => ({
      location: `${SITE_URL}/docs/${page.slug}.html`,
      lastmod: dates.get(page.slug),
      priority: page.sitemapPriority,
    })),
  ];

  const sitemap = [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">',
    ...sitemapEntries.map((entry) =>
      [
        "  <url>",
        `    <loc>${entry.location}</loc>`,
        `    <lastmod>${entry.lastmod}</lastmod>`,
        "    <changefreq>monthly</changefreq>",
        `    <priority>${entry.priority}</priority>`,
        "  </url>",
      ].join("\n"),
    ),
    "</urlset>",
  ].join("\n");

  await writeFile(path.join(DIST_DIR, "sitemap.xml"), `${sitemap}\n`);

  const pages = PAGES.length + 1;
  console.log(`site: ${pages} pages, newest Markdown ${humanDate(hubDate)}`);
}

await build();
