<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';

	onMount(() => {
		const params = new URLSearchParams(window.location.search);
		const edit = params.get('edit');
		const target = edit ? `/dashboard/config?edit=${encodeURIComponent(edit)}` : '/dashboard/config?filter=briefs';
		void goto(target, { replaceState: true });
	});
</script>

<div class="p-8 text-center text-xs text-base-content/50">
	Redirecting to unified <a href="/dashboard/config?filter=briefs" class="text-primary underline">Briefing Setup</a>…
</div>
