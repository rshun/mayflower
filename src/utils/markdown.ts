import { Marked } from "marked";
import hljs from "highlight.js";
import DOMPurify from "dompurify";

function escapeHtml(raw: string): string {
  return raw
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

const markdownCache = new Map<string, string>();
const MAX_MARKDOWN_CACHE = 400;

function createMarked(autoHighlight: boolean): Marked {
  return new Marked({
    gfm: true,
    breaks: true,
    renderer: {
      code({ text, lang }: { text: string; lang?: string }) {
        const normalizedLang = (lang || "").trim().toLowerCase();
        let highlighted = "";
        let displayLang = normalizedLang || "text";
        if (normalizedLang && hljs.getLanguage(normalizedLang)) {
          highlighted = hljs.highlight(text, { language: normalizedLang }).value;
        } else if (autoHighlight) {
          const auto = hljs.highlightAuto(text);
          highlighted = auto.value;
          if (auto.language && !normalizedLang) {
            displayLang = auto.language;
          }
        } else {
          highlighted = escapeHtml(text);
        }
        const encoded = encodeURIComponent(text);
        return `<div class="mf-code-block"><div class="mf-code-header"><span class="mf-code-lang">${escapeHtml(displayLang)}</span><button type="button" class="mf-copy-btn" data-code="${encoded}">复制</button></div><pre><code class="hljs language-${escapeHtml(displayLang)}">${highlighted}</code></pre></div>`;
      },
      link({ href, title, text }: { href: string; title?: string | null; text: string }) {
        const safeHref = escapeHtml(href || "");
        const safeTitle = title ? ` title="${escapeHtml(title)}"` : "";
        return `<a href="${safeHref}"${safeTitle} target="_blank" rel="noopener noreferrer">${text}</a>`;
      },
    },
  });
}

const markedInstance = createMarked(true);
const markedStreamingInstance = createMarked(false);

export function renderMarkdown(source: string): string {
  const input = source || "";
  const cached = markdownCache.get(input);
  if (cached !== undefined) return cached;
  const html = markedInstance.parse(input, { async: false }) as string;
  const clean = DOMPurify.sanitize(html, {
    ADD_ATTR: ["target", "rel", "data-code"],
  });
  if (markdownCache.size >= MAX_MARKDOWN_CACHE) {
    const oldestKey = markdownCache.keys().next().value;
    if (oldestKey !== undefined) markdownCache.delete(oldestKey);
  }
  markdownCache.set(input, clean);
  return clean;
}

export function renderStreamingMarkdown(source: string): string {
  const html = markedStreamingInstance.parse(source || "", { async: false }) as string;
  return DOMPurify.sanitize(html, {
    ADD_ATTR: ["target", "rel", "data-code"],
  });
}

export async function copyCodeFromButton(btn: HTMLElement): Promise<void> {
  const raw = btn.getAttribute("data-code");
  if (raw == null) return;
  const decoded = decodeURIComponent(raw);
  try {
    await navigator.clipboard.writeText(decoded);
    const original = btn.textContent;
    btn.textContent = "已复制";
    btn.classList.add("copied");
    window.setTimeout(() => {
      btn.textContent = original || "复制";
      btn.classList.remove("copied");
    }, 1500);
  } catch {
    btn.textContent = "复制失败";
  }
}
