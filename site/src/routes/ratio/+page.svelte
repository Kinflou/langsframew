<script lang="ts">
	// /ratio/: every declared comparison, a section per kind that has any.
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import RatioCards from '#lib/components/ratio/RatioCards.svelte';
	import type { Comparison } from '#lib/dataset.ts';
	import { RATIO_KINDS, RATIOS } from '#lib/kinds.ts';
	import { under } from '#lib/links.ts';
	import { errText, loadManifest } from '#lib/load.ts';

	let comparisons = $state<Comparison[] | null>(null);
	let err = $state('');
	onMount(() => {
		loadManifest().then(
			(m) => (comparisons = m.comparisons),
			(e) => (err = errText(e))
		);
	});
	let areas = $derived(
		RATIO_KINDS.map((kind) => ({
			kind,
			...RATIOS[kind],
			own: (comparisons ?? []).filter((c) => c.kind === kind)
		})).filter((a) => a.own.length)
	);
</script>

<svelte:head><title>Ratios · {page.data.site.title}</title></svelte:head>

<h1>Ratios</h1>
{#if err}
	<p class="error">{err}</p>
{:else if !comparisons}
	<p class="muted">loading…</p>
{:else if !areas.length}
	<p class="secondary" data-testid="ratio-none">No comparisons are declared.</p>
{/if}
{#each areas as a (a.kind)}
	<section>
		<h2><a href={under(a.path)}>{a.label}</a></h2>
		<RatioCards comparisons={a.own} />
	</section>
{/each}

<style>
	h2 {
		margin-top: 24px;
	}
	h2 a {
		color: inherit;
		text-decoration: none;
	}
	h2 a:hover {
		text-decoration: underline;
	}
</style>
