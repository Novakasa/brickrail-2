// Fails where the UI writes text of its own instead of reading an entry of
// src/text-entries.ts, in the places the `Text` type cannot guard: the text
// of a JSX element, the attributes a browser shows or reads out, and the
// browser's own dialogs. Text is anything with a letter in it.
import { readdirSync, readFileSync } from "node:fs";
import ts from "typescript";

const SRC = new URL("../src/", import.meta.url);
const LETTER = /\p{L}/u;
const ATTRIBUTES = new Set([
  "title",
  "aria-label",
  "placeholder",
  "alt",
  "data-tip",
  "data-reason",
]);
const DIALOGS = new Set(["alert", "confirm", "prompt"]);

/** The literals an expression can come out as, where they hold text. */
function written(node) {
  if (!node) return [];
  if (ts.isParenthesizedExpression(node)) return written(node.expression);
  if (ts.isConditionalExpression(node)) {
    return [...written(node.whenTrue), ...written(node.whenFalse)];
  }
  if (ts.isBinaryExpression(node)) {
    const kind = node.operatorToken.kind;
    if (kind === ts.SyntaxKind.AmpersandAmpersandToken) return written(node.right);
    if (
      kind === ts.SyntaxKind.BarBarToken ||
      kind === ts.SyntaxKind.QuestionQuestionToken
    ) {
      return [...written(node.left), ...written(node.right)];
    }
    return [];
  }
  const parts = ts.isStringLiteralLike(node)
    ? [node.text]
    : ts.isTemplateExpression(node)
      ? [node.head.text, ...node.templateSpans.map((span) => span.literal.text)]
      : [];
  return parts.some((part) => LETTER.test(part)) ? [node] : [];
}

const found = [];
for (const name of readdirSync(SRC)) {
  if (!/\.tsx?$/.test(name)) continue;
  const source = ts.createSourceFile(
    name,
    readFileSync(new URL(name, SRC), "utf8"),
    ts.ScriptTarget.Latest,
    true,
  );
  const visit = (node) => {
    const literals = [];
    if (ts.isJsxText(node) && LETTER.test(node.text)) literals.push(node);
    if (ts.isJsxExpression(node) && !ts.isJsxAttribute(node.parent)) {
      literals.push(...written(node.expression));
    }
    if (ts.isJsxAttribute(node) && ATTRIBUTES.has(node.name.getText())) {
      const value = node.initializer;
      literals.push(...written(value && ts.isJsxExpression(value) ? value.expression : value));
    }
    if (
      ts.isCallExpression(node) &&
      ts.isIdentifier(node.expression) &&
      DIALOGS.has(node.expression.text)
    ) {
      literals.push(...written(node.arguments[0]));
    }
    for (const literal of literals) {
      const { line, character } = source.getLineAndCharacterOfPosition(literal.getStart());
      found.push(`src/${name}:${line + 1}:${character + 1}  ${literal.getText().trim()}`);
    }
    ts.forEachChild(node, visit);
  };
  visit(source);
}

if (found.length) {
  console.error("Text written where it is used; make it an entry of src/text-entries.ts:");
  for (const line of found) console.error(`  ${line}`);
  process.exit(1);
}
