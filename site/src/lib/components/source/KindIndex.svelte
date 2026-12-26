<script lang="ts">
	// /<kind>/: every source of one kind as a card.
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import SourceCards from './SourceCards.svelte';
	import type { Kind, ManifestSource } from '#lib/dataset.ts';
	import { kindLabel } from '#lib/kinds.ts';
	import { errText, loadManifest } from '#lib/load.ts';

	let { kind }: { kind: Kind } = $props();
	let sources = $state<ManifestSource[] | null>(null);
	let err = $state('');
	onMount(() => {
		loadManifest().then(
			(m) => (sources = m.sources.filter((s) => s.kind === kind)),
			(e) => (err = errText(e))
		);
	});
</script>

<svelte:head><title>{kindLabel(kind)} · {page.data.site.title}</title></svelte:head>

<h1>{kindLabel(kind)}</h1>
{#if err}<p class="error">{err}</p>{/if}
{#if sources}
	<p class="secondary">{sources.length} {sources.length === 1 ? 'source' : 'sources'}</p>
	{#if sources.length}<SourceCards {sources} />{:else}<p class="muted">No sources of this kind.</p>{/if}
{:else if !err}
	<p class="muted">loading…</p>
{/if}
