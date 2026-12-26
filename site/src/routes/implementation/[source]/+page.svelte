<script lang="ts">
	// /implementation/<source>/: one conformance source's columns, without the others on its matrix.
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import Matrix from '#lib/components/conformance/Matrix.svelte';
	import type { ManifestSource } from '#lib/dataset.ts';
	import { errText, loadManifest } from '#lib/load.ts';

	let id = $derived(page.params.source ?? '');
	let sources = $state<ManifestSource[] | null>(null);
	let err = $state('');
	onMount(() => {
		loadManifest().then(
			(m) => (sources = m.sources.filter((s) => s.kind === 'conformance')),
			(e) => (err = errText(e))
		);
	});
	let source = $derived(sources?.find((s) => s.id === id));
</script>

<!-- until the source is known, which Matrix's own title then replaces -->
<svelte:head>
	{#if !source}<title>Conformance · {page.data.site.title}</title>{/if}
</svelte:head>

{#if err}
	<p class="error">{err}</p>
{:else if source?.matrix}
	{#key id}
		<Matrix matrix={source.matrix} source={id} />
	{/key}
{:else if sources}
	<p class="error">No conformance source "{id}" in the manifest.</p>
{:else}
	<p class="muted">loading…</p>
{/if}
