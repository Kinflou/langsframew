<script lang="ts">
	// /component/: every declared library and binary as a card, by type.
	import { onMount, tick } from 'svelte';
	import { page } from '$app/state';
	import ComponentCards from '#lib/components/component/ComponentCards.svelte';
	import type { ComponentInfo, ManifestSource } from '#lib/dataset.ts';
	import { byType } from '#lib/kinds.ts';
	import { errText, loadManifest } from '#lib/load.ts';

	let components = $state<ComponentInfo[] | null>(null);
	let sources = $state<ManifestSource[]>([]);
	let err = $state('');
	let groups = $derived(byType(components ?? []));

	onMount(() => {
		loadManifest().then(
			async (m) => {
				sources = m.sources;
				components = m.components;
				// The groups weren't there when the browser looked for the URL's anchor.
				await tick();
				if (location.hash) document.getElementById(location.hash.slice(1))?.scrollIntoView();
			},
			(e) => (err = errText(e))
		);
	});
</script>

<svelte:head><title>Components · {page.data.site.title}</title></svelte:head>

<h1>Components</h1>
<p class="secondary">
	Each binary and library, with the features, tests, benchmarks, fuzz targets and measurements that are its own.
</p>
{#if err}<p class="error">{err}</p>{/if}
{#if components}
	{#each groups as g (g.id)}
		{#if groups.length > 1}<h2 id={g.id}>{g.label}</h2>{/if}
		<ComponentCards components={g.list} {sources} />
	{:else}
		<p class="muted">No components declared.</p>
	{/each}
{:else if !err}
	<p class="muted">loading…</p>
{/if}
