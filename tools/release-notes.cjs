const fs = require('node:fs');
const { execFileSync } = require('node:child_process');

const previous = process.argv[2];
const path = 'rust/changes/*.json';
const args = previous
  ? ['diff', '--name-only', '--diff-filter=A', '-z', previous, 'HEAD', '--', path]
  : ['ls-files', '-z', '--', path];
const files = execFileSync('git', args, { encoding: 'utf8' }).split('\0').filter(Boolean);
const changes = files.map(file => {
  const entry = JSON.parse(fs.readFileSync(file, 'utf8'));
  for (const lang of ['ru', 'en']) {
    if (typeof entry[lang] !== 'string' || !entry[lang].trim()) {
      throw new Error(`${file} requires a ${lang} description`);
    }
    entry[lang] = entry[lang].trim().replace(/\s+/g, ' ');
  }
  return entry;
});

function paragraphs(lang, fallback) {
  return changes.length ? changes.map(entry => entry[lang]).join('\n\n') : fallback;
}

const ru = paragraphs('ru', 'Исправления и улучшения.');
const en = paragraphs('en', 'Fixes and improvements.');
fs.writeFileSync('notes.json', JSON.stringify({ ru, en }));
fs.writeFileSync('notes.txt', ru + '\n\n---\n\n' + en);
