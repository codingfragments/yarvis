<script lang="ts">
	import { renderSidebarMarkdown } from '$lib/dashboard/markdown';
	import { isTauri } from '$lib/services/tauri';

	interface Props {
		text: string;
		inline?: boolean;
		allowLinks?: boolean;
		allowTables?: boolean;
		class?: string;
	}

	let {
		text,
		inline = false,
		allowLinks = true,
		allowTables = true,
		class: className = ''
	}: Props = $props();

	const html = $derived(
		renderSidebarMarkdown(text, {
			inline,
			allowLinks,
			allowTables
		})
	);

	function externalLinks(node: HTMLElement) {
		async function onClick(event: MouseEvent) {
			const target = event.target as HTMLElement | null;
			const anchor = target?.closest('a[href]') as HTMLAnchorElement | null;
			if (!anchor) return;

			const href = anchor.getAttribute('href');
			if (!href) return;

			event.stopPropagation();
			if (isTauri()) {
				event.preventDefault();
				const { open } = await import('@tauri-apps/plugin-shell');
				await open(href);
			}
		}

		node.addEventListener('click', onClick);
		return {
			destroy() {
				node.removeEventListener('click', onClick);
			}
		};
	}
</script>

{#if inline}
	<span class="v2md-inline {className}" use:externalLinks>
		{@html html}
	</span>
{:else}
	<div class="v2md {className}" use:externalLinks>
		{@html html}
	</div>
{/if}

<style>
	.v2md :global(p) {
		margin: 0;
	}

	.v2md :global(p + p),
	.v2md :global(p + ul),
	.v2md :global(p + ol),
	.v2md :global(ul + p),
	.v2md :global(ol + p),
	.v2md :global(p + .v2md-table-wrap),
	.v2md :global(ul + .v2md-table-wrap),
	.v2md :global(.v2md-table-wrap + p),
	.v2md :global(.v2md-table-wrap + ul) {
		margin-top: 0.375rem;
	}

	.v2md :global(.v2md-heading) {
		margin-top: 0.375rem;
		color: var(--color-base-content);
	}

	.v2md :global(strong),
	.v2md-inline :global(strong) {
		font-weight: 600;
		color: var(--color-base-content);
	}

	.v2md :global(em),
	.v2md-inline :global(em) {
		opacity: 0.85;
	}

	.v2md :global(code),
	.v2md-inline :global(code) {
		font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
		font-size: 0.92em;
		padding: 0.05rem 0.25rem;
		border-radius: 0.25rem;
		background: color-mix(in oklch, var(--color-base-content) 8%, transparent);
	}

	.v2md :global(.v2md-pre) {
		margin-top: 0.375rem;
		padding: 0.375rem 0.5rem;
		border-radius: 0.375rem;
		overflow-x: auto;
		background: color-mix(in oklch, var(--color-base-content) 6%, transparent);
	}

	.v2md :global(.v2md-pre code) {
		padding: 0;
		background: transparent;
	}

	.v2md :global(ul) {
		list-style: disc;
		padding-left: 1rem;
		margin: 0;
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
	}

	.v2md :global(ol) {
		list-style: decimal;
		padding-left: 1.15rem;
		margin: 0;
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
	}

	.v2md :global(li) {
		line-height: 1.45;
	}

	.v2md :global(li::marker) {
		color: color-mix(in oklch, var(--color-primary) 75%, transparent);
	}

	.v2md :global(blockquote) {
		margin: 0.35rem 0;
		padding-left: 0.55rem;
		border-left: 2px solid color-mix(in oklch, var(--color-primary) 45%, transparent);
		opacity: 0.85;
	}

	.v2md :global(a),
	.v2md-inline :global(a) {
		color: var(--color-primary);
		text-decoration: underline;
		text-underline-offset: 2px;
	}

	.v2md :global(a:hover),
	.v2md-inline :global(a:hover) {
		opacity: 0.8;
	}

	.v2md :global(.v2md-table-wrap) {
		overflow-x: auto;
		max-width: 100%;
		border-radius: 0.375rem;
		border: 1px solid color-mix(in oklch, var(--color-base-content) 12%, transparent);
	}

	.v2md :global(table) {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.92em;
	}

	.v2md :global(th) {
		text-align: left;
		font-weight: 600;
		padding: 0.25rem 0.45rem;
		background: color-mix(in oklch, var(--color-base-content) 6%, transparent);
		border-bottom: 1px solid color-mix(in oklch, var(--color-base-content) 12%, transparent);
		color: var(--color-base-content);
	}

	.v2md :global(td) {
		padding: 0.25rem 0.45rem;
		vertical-align: top;
		border-top: 1px solid color-mix(in oklch, var(--color-base-content) 8%, transparent);
	}
</style>
