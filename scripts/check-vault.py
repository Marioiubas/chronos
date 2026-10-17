#!/usr/bin/env python3
"""Check repository-local Markdown file links and knowledge-note frontmatter."""
from pathlib import Path
import re
import sys
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
LINK = re.compile(r'(?<!!)\[[^\]\n]*\]\(([^)\n]+)\)')
REQUIRED = ('title', 'type', 'status', 'created', 'updated', 'tags')


def main():
    errors = []
    checked_links = 0
    markdown_files = sorted(
        p for p in ROOT.rglob('*.md')
        if not any(part in {'.git', '.gradle', 'build', '.tooling', '.local'}
                   for part in p.relative_to(ROOT).parts)
    )
    for path in markdown_files:
        body = path.read_text(encoding='utf-8')
        relative = path.relative_to(ROOT)
        if relative.parts[0] == 'docs' and relative.name != 'README.md':
            frontmatter = re.match(r'\A---\n(.*?)\n---\n', body, flags=re.S)
            if frontmatter is None:
                errors.append(f'{relative}: missing YAML frontmatter')
            else:
                for field in REQUIRED:
                    if not re.search(rf'^{field}:\s*\S', frontmatter[1], flags=re.M):
                        errors.append(f'{relative}: missing {field}')
        # Ignore examples inside fenced code; this checker validates file targets,
        # not external URL reachability, Markdown anchors, or a complete YAML schema.
        body = re.sub(r'^```[^\n]*\n.*?^```\s*$', '', body, flags=re.M | re.S)
        for match in LINK.finditer(body):
            raw = match[1].strip()
            target = raw[1:raw.index('>')] if raw.startswith('<') else raw.split()[0]
            parsed = urlsplit(target)
            if parsed.scheme or parsed.netloc or not parsed.path:
                continue
            checked_links += 1
            destination = (path.parent / unquote(parsed.path)).resolve()
            if not destination.is_relative_to(ROOT):
                errors.append(f'{relative}: link escapes repository: {target}')
            elif not destination.exists():
                errors.append(f'{relative}: missing target: {target}')
    if errors:
        print('\n'.join(errors), file=sys.stderr)
        return 1
    print(f'PASS: {len(markdown_files)} Markdown files, {checked_links} local links; '
          'knowledge-note frontmatter present.')
    return 0


if __name__ == '__main__':
    sys.exit(main())
