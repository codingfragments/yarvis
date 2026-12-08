<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';

	onMount(() => {
		void goto('/trackers/oli', { replaceState: true });
	});
</script>

<div class="p-8 text-xs font-mono text-base-content/50">Redirecting to Oli Tracker…</div>
