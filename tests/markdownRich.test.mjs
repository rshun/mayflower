import test from "node:test";
import assert from "node:assert/strict";
import {
  extractMathPlaceholders,
  restoreMathPlaceholders,
} from "../src/services/markdownRich.ts";

test("extracts display ($$...$$ and \\[...\\]) and inline ($...$ and \\(...\\)) math cleanly", () => {
  const src = [
    "行内公式 $E = mc^2$ 与 \\(a_1 + b_2 = c_3\\)。",
    "",
    "$$",
    "\\int_0^1 x^2 \\, dx = \\frac{1}{3}",
    "$$",
    "",
    "另一段块级公式：\\[ \\sum_{k=1}^{n} k = \\frac{n(n+1)}{2} \\]",
    "",
    "中文紧贴公式$x_1 + x_2$结束。",
  ].join("\n");

  const { text, tokens, markerPrefix } = extractMathPlaceholders(src);
  assert.equal(tokens.length, 5);
  assert.deepEqual(
    tokens.map((t) => ({ display: t.display, expr: t.expr })),
    [
      { display: false, expr: "E = mc^2" },
      { display: false, expr: "a_1 + b_2 = c_3" },
      { display: true, expr: "\\int_0^1 x^2 \\, dx = \\frac{1}{3}" },
      { display: true, expr: "\\sum_{k=1}^{n} k = \\frac{n(n+1)}{2}" },
      { display: false, expr: "x_1 + x_2" },
    ],
  );
  assert.ok(!text.includes("_"), "placeholder markers must not contain CommonMark emphasis chars");

  const restored = restoreMathPlaceholders(`<p>${text}</p>`, tokens, markerPrefix);
  assert.ok(restored.includes('class="mf-math-inline"'));
  assert.ok(restored.includes('class="mf-math-block"'));
  assert.ok(restored.includes('data-display="1"'));
  assert.ok(restored.includes('data-display="0"'));
  assert.ok(restored.includes(encodeURIComponent("E = mc^2")));
});

test("ignores code blocks, inline code spans, escaped dollars, and currency values", () => {
  const src = [
    "价格区间：$50 and $60，或者 $100-$200，成本 $19.99 与 $29.99。",
    "转义美元：\\$a + b\\$，或者行内代码 `$a + b$`，双反斜杠 \\\\$c$。",
    "",
    "```bash",
    "echo $HOME $PATH",
    "$$a+b$$",
    "```",
    "",
    "~~~~latex",
    "\\[ E=mc^2 \\]",
    "~~~~",
    "",
    "真正公式：$f(x) = x^2$",
  ].join("\n");

  const { text, tokens } = extractMathPlaceholders(src);
  assert.equal(tokens.length, 2);
  assert.equal(tokens[0].expr, "c");
  assert.equal(tokens[1].expr, "f(x) = x^2");
  assert.ok(text.includes("$50 and $60"));
  assert.ok(text.includes("$100-$200"));
  assert.ok(text.includes("`$a + b$`"));
  assert.ok(text.includes("$$a+b$$"));
  assert.ok(text.includes("\\[ E=mc^2 \\]"));
});

test("escapes HTML in fallback and avoids colliding with existing MFMATH text", () => {
  const src = "Literal MFMATH0END before $x < y & z > 0$";
  const { text, tokens, markerPrefix } = extractMathPlaceholders(src);
  assert.equal(tokens.length, 1);
  assert.ok(text.startsWith("Literal MFMATH0END before MFMATHX"));

  const html = restoreMathPlaceholders(`<p>${text}</p>`, tokens, markerPrefix);
  assert.ok(html.includes("Literal MFMATH0END before "));
  assert.ok(html.includes('<span class="mf-math-inline"'));
  assert.ok(html.includes("&lt; y &amp; z &gt;"));
  assert.ok(!html.includes("< y"));
});
