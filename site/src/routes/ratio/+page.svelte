<script lang="ts">
	// /ratio/: every declared comparison as a card that links to its page.
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import RatioCards from '#lib/RatioCards.svelte';
	import { errText, loadManifest, RATIOS, type Comparison } from '#lib/data.svelte.ts';

	let comparisons = $state<Comparison[] | null>(null);
	let err = $state('');
	onMount(() => {
		loadManifest().then(
			(m) => (comparisons = m.comparisons),
			(e) => (err = errText(e))
		);
	});
</script>

<svelte:head><title>{RATIOS} · {page.data.site.title}</title></svelte:head>

<h1>{RATIOS}</h1>
{#if err}
	<p class="error">{err}</p>
{:else if !comparisons}
	<p class="muted">loading…</p>
{:else if !comparisons.length}
	<p class="secondary" data-testid="ratio-none">No comparisons are declared.</p>
{:else}
	<p class="secondary">{comparisons.length} {comparisons.length === 1 ? 'comparison' : 'comparisons'}, each with every side on one page.</p>
	<RatioCards {comparisons} />
{/if}
