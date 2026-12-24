<script lang="ts">
	// /ratio/<id>/, where a comparison's page was before each kind had an area: on to its page, with what the URL picked.
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { errText, loadManifest, RATIOS, under } from './data.svelte';

	let { id }: { id: string } = $props();
	let err = $state('');
	onMount(async () => {
		try {
			const c = (await loadManifest()).comparisons.find((c) => c.id === id);
			if (!c) throw new Error(`no comparison "${id}" in the manifest`);
			await goto(under(`${RATIOS[c.kind].path}${id}/`) + location.search, { replaceState: true });
		} catch (e) {
			err = errText(e);
		}
	});
</script>

{#if err}<p class="error">{err}</p>{:else}<p class="muted">loading…</p>{/if}
