<script lang="ts">
	// /ratio/: every declared comparison, a section per kind that has any.
	import PageTitle from '#lib/components/shared/PageTitle.svelte';
	import LoadState from '#lib/components/shared/LoadState.svelte';
	import RatioCards from '#lib/components/ratio/RatioCards.svelte';
	import { RATIO_KINDS, RATIOS } from '#lib/kinds.ts';
	import { under } from '#lib/links.ts';
	import { loadManifest } from '#lib/load.ts';
	import { Loading } from '#lib/loading.svelte.ts';

	const manifest = new Loading(loadManifest);
	let areas = $derived(
		RATIO_KINDS.map((kind) => ({
			kind,
			...RATIOS[kind],
			own: (manifest.value?.comparisons ?? []).filter((c) => c.kind === kind)
		})).filter((a) => a.own.length)
	);
</script>

<PageTitle title="Ratios" />
{#if !manifest.value}
	<LoadState of={manifest} />
{:else if !areas.length}
	<p class="secondary" data-testid="ratio-none">No comparisons are declared.</p>
{/if}
{#each areas as a (a.kind)}
	<section>
		<h2><a class="flink" href={under(a.path)}>{a.label}</a></h2>
		<RatioCards comparisons={a.own} />
	</section>
{/each}
