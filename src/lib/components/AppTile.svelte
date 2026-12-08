<script lang="ts">
	import {
		BookOpen,
		Info,
		Layers,
		LayoutDashboard,
		MessageSquarePlus,
		Settings,
		Target
	} from 'lucide-svelte';
	import type { AppTileConfig } from '$lib/types';

	interface Props {
		tile: AppTileConfig;
	}

	let { tile }: Props = $props();

	const iconComponent = $derived.by(() => {
		if (tile.id.startsWith('tracker:')) return Target;
		switch (tile.id) {
			case 'dashboard':
				return LayoutDashboard;
			case 'trackers':
				return Layers;
			case 'oli':
				return Target;
			case 'learning':
				return BookOpen;
			case 'feedback':
				return MessageSquarePlus;
			case 'about':
				return Info;
			case 'settings':
				return Settings;
			default:
				return null;
		}
	});
</script>

{#if tile.available}
	<a
		href={tile.href}
		class="tile-glow group flex flex-col items-center justify-center gap-2.5
			rounded-xl bg-base-200/45 p-5 no-underline
			border border-base-content/10 hover:border-primary/35
			hover:bg-base-200/80 transition-all"
	>
		{#if iconComponent}
			{@const Icon = iconComponent}
			<div
				class="w-10 h-10 rounded-lg bg-base-300/60 border border-base-content/10 flex items-center justify-center transition-transform group-hover:scale-105"
				style:color={tile.accent}
			>
				<Icon class="w-5 h-5" />
			</div>
		{:else}
			<span class="text-3xl transition-transform group-hover:scale-110">{tile.icon}</span>
		{/if}
		<span class="text-sm font-medium text-base-content">{tile.label}</span>
		<span class="text-xs text-base-content/50 text-center">{tile.description}</span>
	</a>
{:else}
	<div
		class="flex flex-col items-center justify-center gap-2.5
			rounded-xl bg-base-200/25 p-5
			border border-base-content/5 opacity-40 cursor-not-allowed"
	>
		<span class="text-2xl">{tile.icon}</span>
		<span class="text-sm font-medium text-base-content/60">{tile.label}</span>
		<span class="text-[10px] text-base-content/30 font-pixel tracking-wider">SOON</span>
	</div>
{/if}
