import { Marked, Renderer, type Tokens } from 'marked';

export interface SidebarMarkdownOptions {
	/** Render inline tokens only (no outer <p> tags) — ideal for bullets and lead-ins. */
	inline?: boolean;
	/** Allow clickable https/http/mailto links (false renders link text as plain text). */
	allowLinks?: boolean;
	/** Allow compact tables (wrapped in a horizontal-scroll container). */
	allowTables?: boolean;
}

const SAFE_URL_RE = /^(?:https?:\/\/|mailto:)/i;

function escapeHtml(raw: string): string {
	return raw
		.replace(/&/g, '&amp;')
		.replace(/</g, '&lt;')
		.replace(/>/g, '&gt;')
		.replace(/"/g, '&quot;')
		.replace(/'/g, '&#39;');
}

function buildSidebarRenderer(opts: Required<SidebarMarkdownOptions>): Renderer {
	const renderer = new Renderer();

	// Never pass raw HTML from untrusted email/Slack/LLM content into {@html}.
	renderer.html = ({ text }: Tokens.HTML | Tokens.Tag) => escapeHtml(text);

	// Gracefully downgrade stray headings to bold sidebar lines instead of giant H1/H2s.
	renderer.heading = function ({ tokens }: Tokens.Heading) {
		const inner = this.parser.parseInline(tokens);
		return `<p class="v2md-heading"><strong>${inner}</strong></p>\n`;
	};

	// Suppress horizontal rules and embedded images in compact sidebar cards.
	renderer.hr = () => '';
	renderer.image = ({ text }: Tokens.Image) => escapeHtml(text || '');

	// Render fenced code blocks as compact escaped <pre><code> blocks.
	renderer.code = ({ text }: Tokens.Code) =>
		`<pre class="v2md-pre"><code>${escapeHtml(text)}</code></pre>\n`;

	// Strict link scheme allowlist; when links are disabled, keep the readable label only.
	renderer.link = function ({ href, title, tokens }: Tokens.Link) {
		const label = this.parser.parseInline(tokens);
		const safeHref = typeof href === 'string' ? href.trim() : '';
		if (!opts.allowLinks || !SAFE_URL_RE.test(safeHref)) {
			return label;
		}
		const titleAttr = title ? ` title="${escapeHtml(title)}"` : '';
		return `<a href="${escapeHtml(safeHref)}" target="_blank" rel="noopener noreferrer"${titleAttr}>${label}</a>`;
	};

	// Wrap tables so narrow sidebar widths (down to 260px) never break layout.
	renderer.table = function (token: Tokens.Table) {
		if (!opts.allowTables) {
			const rows = [
				token.header.map((c) => this.parser.parseInline(c.tokens)).join(' · '),
				...token.rows.map((r) => r.map((c) => this.parser.parseInline(c.tokens)).join(' · '))
			];
			return `<p>${rows.join('<br>')}</p>\n`;
		}
		return `<div class="v2md-table-wrap">${Renderer.prototype.table.call(this, token)}</div>\n`;
	};

	return renderer;
}

/**
 * Render trusted or untrusted Markdown safely for compact Yarvis Dashboard v2 sidebar surfaces.
 */
export function renderSidebarMarkdown(
	source: string | null | undefined,
	options: SidebarMarkdownOptions = {}
): string {
	const raw = (source ?? '').trim();
	if (!raw) return '';

	const opts: Required<SidebarMarkdownOptions> = {
		inline: options.inline ?? false,
		allowLinks: options.allowLinks ?? true,
		allowTables: options.allowTables ?? true
	};

	const instance = new Marked({
		gfm: true,
		breaks: true,
		renderer: buildSidebarRenderer(opts)
	});

	if (opts.inline) {
		return instance.parseInline(raw) as string;
	}
	return instance.parse(raw) as string;
}

/**
 * Strip Markdown syntax to clean, scannable plain text for tight preview cards, Home, and Review
 * so raw `**bold**`, `` `code` ``, or `[label](url)` never leak onto plain-text surfaces.
 */
export function stripMarkdown(source: string | null | undefined): string {
	const raw = (source ?? '').trim();
	if (!raw) return '';

	return (
		raw
			// Remove markdown table divider rows like | --- | :---: |
			.replace(/^\s*\|?(?:\s*:?-{3,}:?\s*\|)+\s*:?-{3,}:?\s*\|?\s*$/gm, ' ')
			// Replace images ![alt](url) -> alt
			.replace(/!\[([^\]]*)\]\([^)]*\)/g, '$1')
			// Replace links [label](url) -> label
			.replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
			// Remove fenced code fences while keeping content
			.replace(/```[^\n]*\n?([\s\S]*?)```/g, '$1')
			// Unwrap inline code `text`
			.replace(/`([^`]+)`/g, '$1')
			// Unwrap bold / italic / strikethrough
			.replace(/(\*\*|__)(.*?)\1/g, '$2')
			.replace(/(\*|_)(?!\s)(.*?)(?<!\s)\1/g, '$2')
			.replace(/~~(.*?)~~/g, '$1')
			// Remove leading ATX headings, blockquotes, and list markers
			.replace(/^\s{0,3}#{1,6}\s+/gm, '')
			.replace(/^\s*>\s?/gm, '')
			.replace(/^\s*(?:[-*+]|\d+\.)\s+/gm, '')
			// Remove leading/trailing table pipes on rows, then collapse inner pipes cleanly
			.replace(/^\s*\|\s*|\s*\|\s*$/gm, '')
			.replace(/\s*\|\s*/g, ' · ')
			// Collapse whitespace & newlines into single spaces for preview rows
			.replace(/\s+/g, ' ')
			.trim()
	);
}
