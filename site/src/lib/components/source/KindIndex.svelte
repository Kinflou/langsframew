<script lang="ts">
	// /<kind>/: every source of one kind as a card.
	import PageTitle from '#lib/components/shared/PageTitle.svelte';
	import LoadState from '#lib/components/shared/LoadState.svelte';
	import SourceCards from './SourceCards.svelte';
	import type { Kind } from '#lib/dataset.ts';
	import { kindLabel } from '#lib/kinds.ts';
	import { loadManifest } from '#lib/load.ts';
	import { Loading } from '#lib/loading.svelte.ts';

	let { kind }: { kind: Kind } = $props();
	const manifest = new Loading(loadManifest);
	let sources = $derived(manifest.value?.sources.filter((s) => s.kind === kind));
</script>

<PageTitle title={kindLabel(kind)} />
<LoadState of={manifest} />
{#if sources}
	<p class="secondary">{sources.length} {sources.length === 1 ? 'source' : 'sources'}</p>
	{#if sources.length}<SourceCards {sources} />{:else}<p class="muted">No sources of this kind.</p>{/if}
{/if}
