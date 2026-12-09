<script lang="ts">
	import '../app.css';
	import { MessageSquarePlus } from 'lucide-svelte';
	import ThemeToggle from '$lib/components/ThemeToggle.svelte';
	import StatusBar from '$lib/components/StatusBar.svelte';
	import FeedbackCaptureModal from '$lib/components/feedback/FeedbackCaptureModal.svelte';
	import { getSettingsStore } from '$lib/stores/settings.svelte';
	import { getRefreshStore } from '$lib/stores/refresh.svelte';
	import { getDashboardV2Store, V2_TAB_KEYS, type V2TabKey } from '$lib/stores/dashboardV2.svelte';
	import { getFeedbackStore } from '$lib/stores/feedback.svelte';
	import { isTauri } from '$lib/services/tauri';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { onMount } from 'svelte';
	import type { SearchHitV2 } from '$lib/types/dashboardV2';
	import pkg from '../../package.json';

	const appVersion = pkg.version;

	let { children } = $props();

	let renderError = $state<{ message: string; reset: () => void } | null>(null);

	function handleRenderError(error: unknown, reset: () => void) {
		console.error('[Yarvis] Render error:', error);
		renderError = {
			message: error instanceof Error ? error.message : String(error),
			reset
		};
	}

	const settingsStore = getSettingsStore();
	const refresh = getRefreshStore();
	const dashboardV2 = getDashboardV2Store();
	const feedbackStore = getFeedbackStore();

	const isTrayWindow = $derived(page.url.pathname === '/tray');

	function openFeedbackForCurrentScreen() {
		const route = `${page.url.pathname}${page.url.search}`;
		feedbackStore.openCapture(route, appVersion);
	}

	const resolvedTheme = $derived(
		settingsStore.current.theme === 'auto'
			? (typeof window !== 'undefined' && window.matchMedia('(prefers-color-scheme: dark)').matches
				? 'macchiato'
				: 'latte')
			: settingsStore.current.theme === 'dark'
				? 'macchiato'
				: 'latte'
	);

	onMount(() => {
		settingsStore.load();

		const onKey = (e: KeyboardEvent) => {
			if (isTrayWindow) return;
			if ((e.metaKey || e.ctrlKey) && e.shiftKey && (e.key === 'f' || e.key === 'F')) {
				e.preventDefault();
				openFeedbackForCurrentScreen();
				return;
			}
			if ((e.metaKey || e.ctrlKey) && (e.key === 'r' || e.key === 'R')) {
				const target = e.target as HTMLElement | null;
				const tag = target?.tagName;
				if (tag === 'INPUT' || tag === 'TEXTAREA' || target?.isContentEditable) return;
				e.preventDefault();
				void refresh.triggerNow();
			}
		};
		window.addEventListener('keydown', onKey);

		let unlistenTray: (() => void) | null = null;
		let unlistenTrayFeedback: (() => void) | null = null;
		if (isTauri() && !isTrayWindow) {
			void import('@tauri-apps/api/event').then(async ({ listen }) => {
				unlistenTray = await listen<{ route: string; search_hit?: SearchHitV2 | null }>(
					'tray:navigate',
					(ev) => {
						const { route, search_hit } = ev.payload;
						const [basePath, hash] = route.split('#');
						if (hash && (V2_TAB_KEYS as readonly string[]).includes(hash)) {
							dashboardV2.setPendingTab(hash as V2TabKey);
						}
						if (search_hit) {
							dashboardV2.setPendingSearchHit(search_hit);
						}
						void goto(basePath || '/dashboard');
					}
				);
				unlistenTrayFeedback = await listen('tray:open-feedback', () => {
					openFeedbackForCurrentScreen();
				});
			});
		}

		return () => {
			window.removeEventListener('keydown', onKey);
			unlistenTray?.();
			unlistenTrayFeedback?.();
			refresh.stop();
		};
	});

	$effect(() => {
		if (!settingsStore.loaded || isTrayWindow) return;
		const dbPath = settingsStore.current.db_path || '~/.yarvis/yarvis.db';
		void feedbackStore.refreshCounts(dbPath);
		refresh.configure({
			enabled: settingsStore.current.auto_refresh_enabled,
			intervalMinutes: settingsStore.current.auto_refresh_interval_minutes
		});
		refresh.start();
	});
</script>

<svelte:window
	onkeydown={(e) => {
		if (e.key === 'Escape' && renderError) {
			e.preventDefault();
			renderError = null;
		}
	}}
/>

{#if isTrayWindow}
	<div data-theme={resolvedTheme} class="h-screen w-screen overflow-hidden bg-base-100 text-base-content">
		{@render children()}
	</div>
{:else}
	<div
		data-theme={resolvedTheme}
		class="min-h-screen bg-base-100 text-base-content"
	>
		<!-- Header bar -->
		<header class="fixed top-0 left-0 right-0 z-40 flex items-center justify-between px-4 py-2.5 bg-base-100/80 backdrop-blur-sm border-b border-base-content/5">
			<a href="/" class="flex items-center gap-2 no-underline">
				<span class="font-pixel text-[9px] tracking-wider text-primary retro-glow">YARVIS</span>
			</a>
			<div class="flex items-center gap-2">
				<button
					type="button"
					class="btn btn-ghost btn-xs gap-1.5 text-base-content/65 hover:text-base-content"
					title="Capture contextual feedback (⌘⇧F)"
					onclick={openFeedbackForCurrentScreen}
				>
					<MessageSquarePlus class="w-3.5 h-3.5 text-primary" />
					<span class="hidden sm:inline text-xs">Feedback</span>
					{#if feedbackStore.counts.new_count > 0}
						<span class="badge badge-xs badge-warning">{feedbackStore.counts.new_count}</span>
					{/if}
				</button>
				<ThemeToggle
					value={settingsStore.current.theme}
					onchange={(mode) => {
						settingsStore.update({ theme: mode });
						settingsStore.save();
					}}
				/>
			</div>
		</header>

		<!-- Main content -->
		<main class="pt-14 pb-10 min-h-screen">
			<svelte:boundary onerror={handleRenderError}>
				{@render children()}
				{#snippet failed()}
					<div class="flex flex-col items-center justify-center h-64 gap-2 text-base-content/30">
						<span class="text-2xl" aria-hidden="true">⚠️</span>
						<span class="text-sm">Page content unavailable — see error dialog</span>
					</div>
				{/snippet}
			</svelte:boundary>
		</main>

		{#if renderError}
			<!-- Error overlay dialog -->
			<div class="fixed inset-0 z-50 flex items-center justify-center">
				<button
					type="button"
					class="absolute inset-0 bg-base-300/60 backdrop-blur-sm cursor-default"
					aria-label="Close error dialog"
					onclick={() => (renderError = null)}
				></button>
				<div
					role="dialog"
					aria-modal="true"
					aria-labelledby="render-error-title"
					class="relative bg-base-100 border border-base-content/10 rounded-xl shadow-xl max-w-lg w-full mx-4 p-5"
				>
					<div class="flex items-start gap-3 mb-3">
						<span class="text-xl mt-0.5" aria-hidden="true">⚠️</span>
						<div>
							<h2 id="render-error-title" class="text-sm font-semibold text-error">Rendering error</h2>
							<p class="text-xs text-base-content/60 mt-0.5">A component crashed and could not be displayed.</p>
						</div>
					</div>
					<pre class="text-xs font-mono bg-base-200 rounded-lg px-3 py-2 overflow-auto max-h-40 text-error/80 whitespace-pre-wrap mb-4">{renderError.message}</pre>
					<div class="flex justify-end gap-2">
						<button
							class="btn btn-sm btn-ghost"
							onclick={() => { const r = renderError!.reset; renderError = null; r(); }}
						>Retry</button>
						<button
							class="btn btn-sm btn-primary"
							onclick={() => window.location.reload()}
						>Reload App</button>
					</div>
				</div>
			</div>
		{/if}

		<!-- Status bar -->
		<StatusBar version={appVersion} />

		<!-- Global Contextual Feedback Modal (⌘⇧F) -->
		<FeedbackCaptureModal />
	</div>
{/if}
