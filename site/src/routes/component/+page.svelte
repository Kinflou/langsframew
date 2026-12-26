<script lang="ts">
	// /component/: every declared library and binary as a card, by type.
	import { page } from '$app/state';
	import ComponentCards from '#lib/components/component/ComponentCards.svelte';
	import LoadState from '#lib/components/shared/LoadState.svelte';
	import { byType } from '#lib/kinds.ts';
	import { loadManifest } from '#lib/load.ts';
	import { Loading } from '#lib/loading.svelte.ts';

	const manifest = new Loading(loadManifest);
	let groups = $derived(byType(manifest.value?.components ?? []));

	// The groups weren't there when the browser looked for the URL's anchor.
	$effect(() => {
		if (manifest.value && location.hash) document.getElementById(location.hash.slice(1))?.scrollIntoView();
	});
</script>

<svelte:head><title>Components · {page.data.site.title}</title></svelte:head>

<h1>Components</h1>
<p class="secondary">
	Each binary and library, with the features, tests, benchmarks, fuzz targets and measurements that are its own.
</p>
{#if manifest.value}
	{#each groups as g (g.id)}
		{#if groups.length > 1}<h2 id={g.id}>{g.label}</h2>{/if}
		<ComponentCards components={g.list} sources={manifest.value.sources} />
	{:else}
		<p class="muted">No components declared.</p>
	{/each}
{:else}
	<LoadState of={manifest} />
{/if}
