export interface MathPlaceholderToken {
  id: number;
  expr: string;
  display: boolean;
  raw: string;
}

export function escapeHtmlText(raw: string): string {
  return raw
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function findFenceCloseLineEnd(
  src: string,
  from: number,
  fenceChar: string,
  fenceLen: number,
): number {
  let pos = from;
  while (pos < src.length) {
    const nl = src.indexOf("\n", pos);
    const lineEnd = nl === -1 ? src.length : nl;
    let p = pos;
    let spaces = 0;
    while (p < lineEnd && src[p] === " " && spaces < 3) {
      spaces++;
      p++;
    }
    let count = 0;
    while (p < lineEnd && src[p] === fenceChar) {
      count++;
      p++;
    }
    if (count >= fenceLen) {
      while (p < lineEnd && (src[p] === " " || src[p] === "\t")) {
        p++;
      }
      if (p === lineEnd) {
        return nl === -1 ? src.length : nl + 1;
      }
    }
    if (nl === -1) break;
    pos = nl + 1;
  }
  return src.length;
}

function tryMatchFencedCodeBlock(src: string, pos: number): number | null {
  if (pos > 0 && src[pos - 1] !== "\n") return null;
  let p = pos;
  let spaces = 0;
  while (p < src.length && src[p] === " " && spaces < 3) {
    spaces++;
    p++;
  }
  if (p >= src.length) return null;
  const fenceChar = src[p];
  if (fenceChar !== "`" && fenceChar !== "~") return null;
  let fenceLen = 0;
  while (p < src.length && src[p] === fenceChar) {
    fenceLen++;
    p++;
  }
  if (fenceLen < 3) return null;
  const nl = src.indexOf("\n", p);
  const infoEnd = nl === -1 ? src.length : nl;
  if (fenceChar === "`") {
    for (let k = p; k < infoEnd; k++) {
      if (src[k] === "`") return null;
    }
  }
  if (nl === -1) return src.length;
  return findFenceCloseLineEnd(src, nl + 1, fenceChar, fenceLen);
}

function tryMatchInlineCodeSpan(src: string, pos: number): { end: number; tickLen: number } | null {
  if (src[pos] !== "`") return null;
  let tickLen = 0;
  while (pos + tickLen < src.length && src[pos + tickLen] === "`") {
    tickLen++;
  }
  let scan = pos + tickLen;
  while (scan < src.length) {
    if (src[scan] === "`") {
      let run = 0;
      while (scan + run < src.length && src[scan + run] === "`") {
        run++;
      }
      if (run === tickLen) {
        return { end: scan + run, tickLen };
      }
      scan += run;
    } else {
      scan++;
    }
  }
  return { end: -1, tickLen };
}

function findMathDelimiterEnd(
  src: string,
  from: number,
  delim: "$$" | "\\]" | "\\)" | "$",
  singleLine: boolean,
): number {
  let j = from;
  while (j < src.length) {
    const ch = src[j];
    if (singleLine && ch === "\n") return -1;
    if (ch === "\\") {
      if (delim === "\\]" && src[j + 1] === "]") return j;
      if (delim === "\\)" && src[j + 1] === ")") return j;
      if (j + 1 < src.length) {
        j += 2;
        continue;
      }
      return -1;
    }
    if (delim === "$$" && ch === "$" && src[j + 1] === "$") {
      return j;
    }
    if (delim === "$" && ch === "$") {
      return j;
    }
    j++;
  }
  return -1;
}

/**
 * Extracts LaTeX formulas into inert HTML-safe placeholders before Markdown parsing
 * so marked does not corrupt underscores, asterisks, or backslashes inside equations.
 * Fenced code blocks, inline code spans, escaped dollars (\$), and currency strings
 * such as "$50 and $60" or "$100-$200" are left untouched.
 */
export function extractMathPlaceholders(markdown: string): {
  text: string;
  tokens: MathPlaceholderToken[];
  markerPrefix: string;
} {
  if (!markdown || (!markdown.includes("$") && !markdown.includes("\\[") && !markdown.includes("\\("))) {
    return { text: markdown || "", tokens: [], markerPrefix: "MFMATH" };
  }

  let markerPrefix = "MFMATH";
  while (markdown.includes(markerPrefix)) {
    markerPrefix += "X";
  }

  const tokens: MathPlaceholderToken[] = [];
  let out = "";
  let i = 0;

  while (i < markdown.length) {
    const fenceEnd = tryMatchFencedCodeBlock(markdown, i);
    if (fenceEnd !== null) {
      out += markdown.slice(i, fenceEnd);
      i = fenceEnd;
      continue;
    }

    if (markdown[i] === "`") {
      const codeSpan = tryMatchInlineCodeSpan(markdown, i);
      if (codeSpan) {
        if (codeSpan.end > 0) {
          out += markdown.slice(i, codeSpan.end);
          i = codeSpan.end;
        } else {
          out += markdown.slice(i, i + codeSpan.tickLen);
          i += codeSpan.tickLen;
        }
        continue;
      }
    }

    if (markdown[i] === "\\" && i + 1 < markdown.length) {
      const next = markdown[i + 1];
      if (next === "\\" || next === "$") {
        out += markdown.slice(i, i + 2);
        i += 2;
        continue;
      }
      if (next === "[") {
        const closePos = findMathDelimiterEnd(markdown, i + 2, "\\]", false);
        if (closePos > i + 2) {
          const expr = markdown.slice(i + 2, closePos).trim();
          if (expr.length > 0) {
            const id = tokens.length;
            const raw = markdown.slice(i, closePos + 2);
            tokens.push({ id, expr, display: true, raw });
            out += `${markerPrefix}${id}END`;
            i = closePos + 2;
            continue;
          }
        }
        out += "\\[";
        i += 2;
        continue;
      }
      if (next === "(") {
        const closePos = findMathDelimiterEnd(markdown, i + 2, "\\)", true);
        if (closePos > i + 2) {
          const expr = markdown.slice(i + 2, closePos).trim();
          if (expr.length > 0) {
            const id = tokens.length;
            const raw = markdown.slice(i, closePos + 2);
            tokens.push({ id, expr, display: false, raw });
            out += `${markerPrefix}${id}END`;
            i = closePos + 2;
            continue;
          }
        }
        out += "\\(";
        i += 2;
        continue;
      }
      out += "\\";
      i += 1;
      continue;
    }

    if (markdown[i] === "$") {
      if (markdown[i + 1] === "$") {
        const closePos = findMathDelimiterEnd(markdown, i + 2, "$$", false);
        if (closePos > i + 2) {
          const expr = markdown.slice(i + 2, closePos).trim();
          if (expr.length > 0) {
            const id = tokens.length;
            const raw = markdown.slice(i, closePos + 2);
            tokens.push({ id, expr, display: true, raw });
            out += `${markerPrefix}${id}END`;
            i = closePos + 2;
            continue;
          }
        }
        out += "$$";
        i += 2;
        continue;
      }

      const prevCh = i > 0 ? markdown[i - 1] : "";
      const nextCh = i + 1 < markdown.length ? markdown[i + 1] : "";
      const prevBlocked = prevCh !== "" && /[A-Za-z0-9$]/.test(prevCh);
      const nextBlocked = nextCh === "" || /\s/.test(nextCh) || nextCh === "$";
      if (!prevBlocked && !nextBlocked) {
        const closePos = findMathDelimiterEnd(markdown, i + 1, "$", true);
        if (closePos > i + 1) {
          const beforeClose = markdown[closePos - 1];
          const afterClose = closePos + 1 < markdown.length ? markdown[closePos + 1] : "";
          const closeLeftOk = !/\s/.test(beforeClose);
          const closeRightOk = afterClose === "" || (!/[0-9$]/.test(afterClose));
          const expr = markdown.slice(i + 1, closePos).trim();
          if (closeLeftOk && closeRightOk && expr.length > 0) {
            const id = tokens.length;
            const raw = markdown.slice(i, closePos + 1);
            tokens.push({ id, expr, display: false, raw });
            out += `${markerPrefix}${id}END`;
            i = closePos + 1;
            continue;
          }
        }
      }
      out += "$";
      i += 1;
      continue;
    }

    out += markdown[i];
    i += 1;
  }

  return { text: out, tokens, markerPrefix };
}

export function restoreMathPlaceholders(
  html: string,
  tokens: MathPlaceholderToken[],
  markerPrefix = "MFMATH",
): string {
  if (!tokens.length) return html;
  let result = html;
  for (const token of tokens) {
    const cls = token.display ? "mf-math-block" : "mf-math-inline";
    const displayFlag = token.display ? "1" : "0";
    const encoded = encodeURIComponent(token.expr);
    const replacement = `<span class="${cls}" data-math="${encoded}" data-display="${displayFlag}"><code class="mf-math-fallback">${escapeHtmlText(token.raw)}</code></span>`;
    result = result.replace(`${markerPrefix}${token.id}END`, replacement);
  }
  return result;
}
