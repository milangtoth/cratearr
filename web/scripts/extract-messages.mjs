// Rewrites src/i18n/locale/en.json from the defineMessages() calls in src.
// Run it with `pnpm i18n` after you add or change a message.
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import ts from 'typescript';

const src = new URL('../src/', import.meta.url);
const messages = {};

for (const file of readdirSync(src, { recursive: true })) {
  if (!/\.tsx?$/.test(file)) continue;
  const text = readFileSync(new URL(file, src), 'utf8');
  if (!text.includes('defineMessages(')) continue;
  const visit = (node) => {
    if (
      ts.isCallExpression(node) &&
      node.expression.getText() === 'defineMessages' &&
      node.arguments.length === 2 &&
      ts.isStringLiteral(node.arguments[0])
    ) {
      for (const property of node.arguments[1].properties) {
        messages[`${node.arguments[0].text}.${property.name.text}`] =
          property.initializer.text;
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(
    ts.createSourceFile(
      file,
      text,
      ts.ScriptTarget.Latest,
      true,
      ts.ScriptKind.TSX
    )
  );
}

const sorted = Object.fromEntries(
  Object.entries(messages).sort(([a], [b]) => (a < b ? -1 : 1))
);
writeFileSync(
  new URL('i18n/locale/en.json', src),
  `${JSON.stringify(sorted, null, 2)}\n`
);
