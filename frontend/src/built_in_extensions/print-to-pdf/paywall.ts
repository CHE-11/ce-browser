/**
 * Shows the whole article on pages that load it and then hide it: sign-in gates are removed,
 * hidden or clipped paragraphs come back, and text the page shipped in its JSON-LD or
 * hydration state replaces a truncated copy. Only what the tab already loaded is used.
 */

import { ExtractedPage } from "@type/browser";

const ID_ATTR = "data-ce-id";

const GATE_SELECTORS = [
  "#gateway-content",
  "[data-testid*='gateway' i]",
  "[id*='regwall' i]",
  "[class*='regwall' i]",
  "[id*='paywall' i]",
  "[class*='paywall' i]",
  "[class*='subscribe-wall' i]",
  "[class*='truncat' i][class*='overlay' i]",
  ".tp-modal",
  ".tp-backdrop",
  ".tp-container-inner",
  "[class*='piano' i]",
];

/** Class and id tokens of gates, split on `-` and `_`. Substrings such as `parameter` do not match. */
const GATE_TOKENS = /^(gateway|meter|metered|paywall|paywalled|regwall|piano)$/i;

const LOCK_CLASSES = ["truncated", "is-truncated", "is-locked", "locked", "paywalled", "is-paywalled", "modal-open", "no-scroll", "noscroll", "overflow-hidden"];

export const ARTICLE_BODY_SELECTORS = [
  "[itemprop='articleBody']",
  "section[name='articleBody']",
  "[class*='article-body' i]",
  "[class*='article__body' i]",
  "[class*='articleBody' i]",
  "[class*='story-body' i]",
  "[class*='post-content' i]",
  "[class*='entry-content' i]",
  "article",
  "main",
];

const STORY_TOKENS = /^(article|prose|story|articleBody)$/i;

/**
 * True when `element` is or wraps the story. Some sites put `paywall` on the article
 * container itself, so a gate name alone is not enough to remove an element.
 */
export function holdsArticle(element: Element) {
  if (tokensOf(element).some((token) => STORY_TOKENS.test(token))) {
    return true;
  }
  const selector = ARTICLE_BODY_SELECTORS.join(", ");
  return element.matches(selector) || element.querySelector(selector) !== null;
}

function textLength(node: Node | null) {
  return node?.textContent?.replace(/\s+/g, " ").trim().length ?? 0;
}

function tokensOf(element: Element) {
  const names = `${element.getAttribute("id") ?? ""} ${element.getAttribute("class") ?? ""}`;
  return names.split(/[\s_-]+/).filter(Boolean);
}

function clearClip(element: HTMLElement) {
  const style = element.style;
  if (style.display === "none") {
    style.removeProperty("display");
  }
  if (style.visibility === "hidden") {
    style.removeProperty("visibility");
  }
  if (/hidden|clip/.test(`${style.overflow} ${style.overflowY}`)) {
    for (const property of ["max-height", "height", "overflow", "overflow-y"]) {
      style.removeProperty(property);
    }
  }
  style.removeProperty("mask-image");
  style.removeProperty("-webkit-mask-image");
  if (!element.getAttribute("style")?.trim()) {
    element.removeAttribute("style");
  }
}

/**
 * Removes gate overlays and brings back paragraphs the page hid inline. Runs on the parsed
 * page before clutter removal. Returns the number of gates removed.
 */
export function unlockDocument(doc: Document) {
  const body = doc.body;
  if (!body) {
    return 0;
  }
  const total = Math.max(1, textLength(body));
  const gates = new Set<Element>();
  for (const selector of GATE_SELECTORS) {
    try {
      body.querySelectorAll(selector).forEach((element) => gates.add(element));
    } catch {
      // A selector this engine rejects is skipped.
    }
  }
  body.querySelectorAll("[class], [id]").forEach((element) => {
    if (tokensOf(element).some((token) => GATE_TOKENS.test(token))) {
      gates.add(element);
    }
  });
  let removed = 0;
  for (const gate of gates) {
    if (!gate.isConnected || gate === body || gate.closest("[data-ce-keep]")) {
      continue;
    }
    if (textLength(gate) > total * 0.45 || gate.querySelectorAll("p").length > 6 || holdsArticle(gate)) {
      continue;
    }
    gate.remove();
    removed += 1;
  }

  for (const selector of ARTICLE_BODY_SELECTORS) {
    body.querySelectorAll<HTMLElement>(selector).forEach((container) => {
      for (let node: HTMLElement | null = container; node && node !== body; node = node.parentElement) {
        clearClip(node);
      }
      container.querySelectorAll<HTMLElement>("[hidden], [aria-hidden='true'], [style]").forEach((element) => {
        if (element.tagName !== "P" && !element.querySelector("p")) {
          return;
        }
        element.removeAttribute("hidden");
        element.removeAttribute("aria-hidden");
        clearClip(element);
      });
    });
  }

  for (const name of LOCK_CLASSES) {
    body.querySelectorAll(`.${name}`).forEach((element) => element.classList.remove(name));
  }
  for (const node of [doc.documentElement, body]) {
    node.classList.remove(...LOCK_CLASSES);
    node.style.removeProperty("overflow");
    node.style.removeProperty("position");
    node.style.removeProperty("height");
  }
  return removed;
}

// Text from embedded data.

type Json = null | boolean | number | string | Json[] | { [key: string]: Json };
type JsonObject = { [key: string]: Json };

type Inline = { text: string; href?: string; bold?: boolean; italic?: boolean };
type Block = { kind: "p" | "h2" | "h3" | "h4" | "blockquote"; inlines: Inline[] } | { kind: "list"; ordered: boolean; items: Inline[][] };

const MAX_DEPTH = 40;

const SKIP_TYPES =
  /image|photo|video|audio|slideshow|gallery|dropzone|^ad|ad$|advert|embed|interactive|related|header.*block|byline|timestamp|caption|credit|pullquote|rule|divider|recirc|newsletter|promo|summary/i;

function isObject(value: Json | undefined): value is JsonObject {
  return !!value && typeof value === "object" && !Array.isArray(value);
}

function typeOf(node: JsonObject) {
  for (const key of ["__typename", "_type", "nodeType", "type"]) {
    const value = node[key];
    if (typeof value === "string") {
      return value;
    }
  }
  return "";
}

/** Apollo and similar stores replace nested objects with references into the root. */
function resolve(value: Json | undefined, root: JsonObject, depth = 0): Json | undefined {
  if (!isObject(value) || depth > 4) {
    return value;
  }
  const ref = typeof value.__ref === "string" ? value.__ref : value.type === "id" && typeof value.id === "string" ? value.id : null;
  if (ref && isObject(root[ref])) {
    return resolve(root[ref], root, depth + 1);
  }
  return value;
}

function htmlText(html: string) {
  return new DOMParser().parseFromString(html, "text/html").body.textContent ?? "";
}

function hrefOf(node: JsonObject, root: JsonObject) {
  for (const key of ["url", "href", "uri"]) {
    const value = node[key];
    if (typeof value === "string") {
      return value;
    }
  }
  const attrs = resolve(node.attrs ?? node.data, root);
  if (isObject(attrs)) {
    for (const key of ["href", "url", "uri"]) {
      const value = attrs[key];
      if (typeof value === "string") {
        return value;
      }
    }
  }
  const formats = node.formats;
  if (Array.isArray(formats)) {
    for (const entry of formats) {
      const format = resolve(entry, root);
      if (isObject(format) && typeof format.url === "string") {
        return format.url;
      }
    }
  }
  return undefined;
}

function styled(node: JsonObject, root: JsonObject) {
  const names: string[] = [];
  for (const key of ["formats", "marks"]) {
    const list = node[key];
    if (Array.isArray(list)) {
      for (const entry of list) {
        const format = resolve(entry, root);
        if (isObject(format)) {
          names.push(typeOf(format));
        } else if (typeof format === "string") {
          names.push(format);
        }
      }
    }
  }
  return { bold: names.some((name) => /bold|strong/i.test(name)), italic: names.some((name) => /italic|^em$/i.test(name)) };
}

function inlinesOf(value: Json | undefined, root: JsonObject, depth: number, link?: string): Inline[] {
  const node = resolve(value, root);
  if (depth > MAX_DEPTH || node === undefined || node === null) {
    return [];
  }
  if (typeof node === "string") {
    return node ? [{ text: node, href: link }] : [];
  }
  if (Array.isArray(node)) {
    return node.flatMap((item) => inlinesOf(item, root, depth + 1, link));
  }
  if (!isObject(node)) {
    return [];
  }
  const type = typeOf(node);
  if (type && SKIP_TYPES.test(type)) {
    return [];
  }
  const href = /link|hyperlink|anchor/i.test(type) || node.href || node.formats ? (hrefOf(node, root) ?? link) : link;
  if (typeof node.text === "string") {
    return [{ text: node.text, href, ...styled(node, root) }];
  }
  if (typeof node.value === "string" && !node.content && !node.children) {
    return [{ text: node.value, href, ...styled(node, root) }];
  }
  if (/linebreak|^br$/i.test(type)) {
    return [{ text: " " }];
  }
  for (const key of ["content", "children", "inlines"]) {
    if (Array.isArray(node[key])) {
      return inlinesOf(node[key], root, depth + 1, href);
    }
  }
  if (typeof node.html === "string") {
    return [{ text: htmlText(node.html), href }];
  }
  return [];
}

function inlineLength(inlines: Inline[]) {
  return inlines.reduce((sum, inline) => sum + inline.text.trim().length, 0);
}

function childBlocks(node: JsonObject) {
  for (const key of ["content", "children", "blocks", "items"]) {
    if (Array.isArray(node[key])) {
      return node[key] as Json[];
    }
  }
  return null;
}

/** One body block, or null when the node is not prose. */
function blockOf(value: Json, root: JsonObject, depth: number): Block | null {
  const node = resolve(value, root);
  if (!isObject(node) || depth > MAX_DEPTH) {
    return null;
  }
  const type = typeOf(node);
  if (type && SKIP_TYPES.test(type)) {
    return null;
  }
  const heading = /heading|^h([2-6])$/i.exec(type);
  if (heading) {
    const level = Number(/([2-6])/.exec(type)?.[1] ?? (typeof node.level === "number" ? node.level : 2));
    const inlines = inlinesOf(childBlocks(node) ?? node, root, depth + 1);
    const kind = level <= 2 ? "h2" : level === 3 ? "h3" : "h4";
    return inlineLength(inlines) > 0 ? { kind, inlines } : null;
  }
  if (/list(block)?$|^(ul|ol)$|bulleted|numbered/i.test(type) && !/item/i.test(type)) {
    const items = (childBlocks(node) ?? [])
      .map((item) => inlinesOf(item, root, depth + 1))
      .filter((inlines) => inlineLength(inlines) > 0);
    const ordered = /ordered|numbered|^ol$/i.test(type) || node.style === "NUMBERED" || node.ordered === true;
    return items.length > 0 ? { kind: "list", ordered, items } : null;
  }
  if (/blockquote|^quote$/i.test(type)) {
    const inlines = inlinesOf(childBlocks(node) ?? node, root, depth + 1);
    return inlineLength(inlines) > 0 ? { kind: "blockquote", inlines } : null;
  }
  if (type && !/paragraph|^p$|text|detail/i.test(type)) {
    return null;
  }
  const inlines = inlinesOf(node, root, depth + 1);
  return inlineLength(inlines) >= 2 ? { kind: "p", inlines } : null;
}

/** The array in the data that reads most like an article body. */
function bestBlockGroup(data: Json, root: JsonObject) {
  let best: Block[] = [];
  let bestScore = 0;
  const seen = new Set<Json>();
  const visit = (value: Json | undefined, depth: number) => {
    const node = resolve(value, root);
    if (!node || typeof node !== "object" || depth > MAX_DEPTH || seen.has(node)) {
      return;
    }
    seen.add(node);
    if (Array.isArray(node)) {
      const blocks: Block[] = [];
      let paragraphs = 0;
      let score = 0;
      for (const item of node) {
        const block = blockOf(item, root, depth + 1);
        if (!block) {
          continue;
        }
        blocks.push(block);
        if (block.kind === "p") {
          paragraphs += 1;
          score += inlineLength(block.inlines);
        } else if (block.kind === "list") {
          score += block.items.reduce((sum, inlines) => sum + inlineLength(inlines), 0);
        } else {
          score += inlineLength(block.inlines);
        }
      }
      if (paragraphs >= 3 && score > bestScore) {
        best = blocks;
        bestScore = score;
      }
      node.forEach((item) => visit(item, depth + 1));
      return;
    }
    for (const child of Object.values(node)) {
      visit(child, depth + 1);
    }
  };
  visit(data, 0);
  return { blocks: best, length: bestScore };
}

/** The longest `articleBody` string anywhere in the data, as JSON-LD carries it. */
function longestArticleBody(data: Json) {
  let best = "";
  const seen = new Set<Json>();
  const visit = (node: Json | undefined, depth: number) => {
    if (!node || typeof node !== "object" || depth > MAX_DEPTH || seen.has(node)) {
      return;
    }
    seen.add(node);
    if (Array.isArray(node)) {
      node.forEach((item) => visit(item, depth + 1));
      return;
    }
    for (const [key, value] of Object.entries(node)) {
      if (key === "articleBody" && typeof value === "string" && value.length > best.length) {
        best = value;
      } else {
        visit(value, depth + 1);
      }
    }
  };
  visit(data, 0);
  return best.includes("<") ? htmlText(best) : best;
}

function parseJson(text: string): Json | undefined {
  try {
    return JSON.parse(text) as Json;
  } catch {
    return undefined;
  }
}

function appendInlines(doc: Document, parent: Element, inlines: Inline[]) {
  for (const inline of inlines) {
    let node: Node = doc.createTextNode(inline.text);
    if (inline.italic) {
      const em = doc.createElement("em");
      em.appendChild(node);
      node = em;
    }
    if (inline.bold) {
      const strong = doc.createElement("strong");
      strong.appendChild(node);
      node = strong;
    }
    if (inline.href && /^(https?:|\/)/i.test(inline.href)) {
      const link = doc.createElement("a");
      link.setAttribute("href", inline.href);
      link.appendChild(node);
      node = link;
    }
    parent.appendChild(node);
  }
}

function renderBlocks(doc: Document, blocks: Block[]) {
  const root = doc.createElement("div");
  for (const block of blocks) {
    if (block.kind === "list") {
      const list = doc.createElement(block.ordered ? "ol" : "ul");
      for (const inlines of block.items) {
        const item = doc.createElement("li");
        appendInlines(doc, item, inlines);
        list.appendChild(item);
      }
      root.appendChild(list);
      continue;
    }
    const element = doc.createElement(block.kind);
    if (block.kind === "blockquote") {
      const paragraph = doc.createElement("p");
      appendInlines(doc, paragraph, block.inlines);
      element.appendChild(paragraph);
    } else {
      appendInlines(doc, element, block.inlines);
    }
    root.appendChild(element);
  }
  return root;
}

function renderPlainText(doc: Document, text: string) {
  const root = doc.createElement("div");
  const parts = text.includes("\n\n") ? text.split(/\n\s*\n/) : text.split(/\n/);
  for (const part of parts) {
    const clean = part.replace(/\s+/g, " ").trim();
    if (!clean) {
      continue;
    }
    const paragraph = doc.createElement("p");
    paragraph.textContent = clean;
    root.appendChild(paragraph);
  }
  return root;
}

function tagIds(root: Element) {
  let next = 0;
  root.querySelectorAll("*").forEach((element) => element.setAttribute(ID_ATTR, `ce-r${(next++).toString(36)}`));
}

/**
 * The article as the page's embedded data has it, built in `doc`, or null when the data holds
 * no article text. Every element gets a `ce-r` id so edits apply to it.
 */
export function recoverArticle(page: ExtractedPage, doc: Document): HTMLElement | null {
  let bestBlocks: Block[] = [];
  let blocksLength = 0;
  let plain = "";
  for (const text of page.embeddedData ?? []) {
    const data = parseJson(text);
    if (data === undefined || data === null || typeof data !== "object") {
      continue;
    }
    const root = isObject(data) ? data : {};
    const group = bestBlockGroup(data, root);
    if (group.length > blocksLength) {
      bestBlocks = group.blocks;
      blocksLength = group.length;
    }
    const body = longestArticleBody(data);
    if (body.length > plain.length) {
      plain = body;
    }
  }
  const plainLength = plain.replace(/\s+/g, " ").trim().length;
  if (Math.max(blocksLength, plainLength) < 200) {
    return null;
  }
  const recovered = blocksLength >= plainLength * 0.9 ? renderBlocks(doc, bestBlocks) : renderPlainText(doc, plain);
  tagIds(recovered);
  return recovered;
}

/** The first image of the story, kept above recovered text, which carries none. */
function leadMedia(article: Element) {
  const first = article.querySelector("figure, picture, img");
  if (!first) {
    return null;
  }
  const firstParagraph = article.querySelector("p");
  if (firstParagraph && firstParagraph.compareDocumentPosition(first) & Node.DOCUMENT_POSITION_FOLLOWING) {
    return null;
  }
  return first.closest("figure") ?? first;
}

/** The recovered text when it is clearly longer than what the page showed. */
export function recoveredWins(shown: Element | null, recovered: HTMLElement | null) {
  return !!recovered && textLength(recovered) >= Math.max(200, textLength(shown) * 1.3);
}

/**
 * Picks the richer of the article read from the page and the one recovered from its data.
 * Returns the article to use and whether the recovered text won.
 */
export function pickRicher(domArticle: HTMLElement | null, recovered: HTMLElement | null) {
  if (!recovered || !recoveredWins(domArticle, recovered)) {
    return { article: domArticle, recovered: false };
  }
  const lead = domArticle ? leadMedia(domArticle) : null;
  if (lead) {
    recovered.prepend(recovered.ownerDocument.importNode(lead, true));
  }
  return { article: recovered, recovered: true };
}

/**
 * Full-page mode: puts the recovered text into the page's own article body, keeping its
 * lead image. Returns true when the body was replaced.
 */
export function replaceArticleBody(doc: Document, recovered: HTMLElement | null) {
  if (!recovered || !doc.body) {
    return false;
  }
  let target: Element | null = null;
  for (const selector of ARTICLE_BODY_SELECTORS) {
    target = doc.body.querySelector(selector);
    if (target) {
      break;
    }
  }
  if (!target || !recoveredWins(target, recovered)) {
    return false;
  }
  const lead = leadMedia(target);
  const nodes = Array.from(recovered.childNodes).map((node) => doc.importNode(node, true));
  target.replaceChildren(...(lead ? [lead] : []), ...nodes);
  return true;
}
