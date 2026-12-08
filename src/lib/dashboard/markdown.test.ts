// @ts-expect-error — bun:test is provided at runtime by Bun
import { describe, expect, test } from 'bun:test';
import { renderSidebarMarkdown, stripMarkdown } from './markdown';

describe('renderSidebarMarkdown', () => {
	test('renders bold dates, bullet lists, inline code, and italic sources', () => {
		const md = `- **Dec 8** — Ai asked to move call *[Gmail]*\n- **Sep 28** — Discussed in \`#corpdev-backroom\` *[Slack]*`;
		const html = renderSidebarMarkdown(md);
		expect(html).toContain('<ul>');
		expect(html).toContain('<strong>Dec 8</strong>');
		expect(html).toContain('<em>[Gmail]</em>');
		expect(html).toContain('<code>#corpdev-backroom</code>');
	});

	test('escapes raw HTML and blocks javascript: links', () => {
		const md = `<img src=x onerror=alert(1)> [click](javascript:alert(2)) [safe](https://example.com/a)`;
		const html = renderSidebarMarkdown(md);
		expect(html).not.toContain('<img');
		expect(html).toContain('&lt;img');
		expect(html).not.toContain('javascript:');
		expect(html).toContain('click');
		expect(html).toContain('href="https://example.com/a"');
	});

	test('downgrades stray headings and wraps compact tables', () => {
		const md = `## Section\n\n| Metric | Value |\n| --- | --- |\n| Cash | 315M |`;
		const html = renderSidebarMarkdown(md);
		expect(html).not.toContain('<h2');
		expect(html).toContain('<p class="v2md-heading"><strong>Section</strong></p>');
		expect(html).toContain('<div class="v2md-table-wrap"><table>');
	});

	test('inline mode omits outer paragraph wrapper', () => {
		const html = renderSidebarMarkdown('**Fugu trial:** Claim credits.', { inline: true });
		expect(html).toBe('<strong>Fugu trial:</strong> Claim credits.');
	});
});

describe('stripMarkdown', () => {
	test('strips bold, italic, code, links, list markers, and tables cleanly', () => {
		const md = `- **Dec 8** — Check [notes](https://example.com) in \`#corpdev\` *(unverified)*\n| Metric | Value |\n| --- | --- |\n| ARR | 50M |`;
		expect(stripMarkdown(md)).toBe(
			'Dec 8 — Check notes in #corpdev (unverified) Metric · Value ARR · 50M'
		);
	});
});
