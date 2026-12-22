<script lang="ts">
	// /component/: every declared binary and library as a card.
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import ComponentCards from '#lib/ComponentCards.svelte';
	import { errText, loadManifest, type ComponentInfo, type ManifestSource } from '#lib/data.svelte.ts';

	let components = $state<ComponentInfo[] | null>(null);
	let sources = $state<ManifestSource[]>([]);
	let err = $state('');
	onMount(() => {
		loadManifest().then(
			(m) => ((sources = m.sources), (components = m.components)),
			(e) => (err = errText(e))
		);
	});
</script>

<svelte:head><title>Components · {page.data.site.title}</title></svelte:head>

<h1>Components</h1>
<p class="secondary">Each binary and library, with the features, tests, benchmarks, fuzz targets and measurements that are its own.</p>
{#if err}<p class="error">{err}</p>{/if}
{#if components}
	{#if components.length}<ComponentCards {components} {sources} />{:else}<p class="muted">No components declared.</p>{/if}
{:else if !err}
	<p class="muted">loading…</p>
{/if}
