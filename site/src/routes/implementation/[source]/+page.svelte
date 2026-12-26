<script lang="ts">
	// /implementation/<source>/: one conformance source's columns, without the others on its matrix.
	import { page } from '$app/state';
	import Matrix from '#lib/components/conformance/Matrix.svelte';
	import LoadState from '#lib/components/shared/LoadState.svelte';
	import { loadManifest } from '#lib/load.ts';
	import { Loading } from '#lib/loading.svelte.ts';
	import type { PageProps } from './$types';

	let { params }: PageProps = $props();
	const manifest = new Loading(loadManifest);
	let source = $derived(manifest.value?.sources.find((s) => s.kind === 'conformance' && s.id === params.source));
</script>

<!-- until the source is known, which Matrix's own title then replaces -->
<svelte:head>
	{#if !source}<title>Conformance · {page.data.site.title}</title>{/if}
</svelte:head>

{#if source?.matrix}
	{#key params.source}
		<Matrix matrix={source.matrix} source={params.source} />
	{/key}
{:else if manifest.value}
	<p class="error">No conformance source "{params.source}" in the manifest.</p>
{:else}
	<LoadState of={manifest} />
{/if}
