<script lang="ts">
	// One card per source: status, latest version, a sparkline over the newest cycle.
	// Everything comes from the one summary file, never from a source's own data.
	import Card from '#lib/components/shared/Card.svelte';
	import Sparkline from '#lib/components/chart/Sparkline.svelte';
	import { onMount } from 'svelte';
	import type { CardSummary, ManifestSource } from '#lib/dataset.ts';
	import { errText, loadSummary } from '#lib/load.ts';
	import { shortDate } from '#lib/format.ts';

	let { sources }: { sources: ManifestSource[] } = $props();

	const href = (m: ManifestSource) => (m.kind === 'conformance' ? `/implementation/${m.id}/` : `/${m.kind}/${m.id}/`);

	let summary = $state<Record<string, CardSummary>>({});
	let err = $state('');
	onMount(() => {
		loadSummary().then(
			(x) => (summary = x.sources),
			(e) => (err = errText(e))
		);
	});
</script>

{#if err}<p class="error">{err}</p>{/if}
<div class="cards">
	{#each sources as m (m.id)}
		{const c = $derived(summary[m.id])}
		<Card href={href(m)} kind="{m.kind}{m.matrix ? ` · ${m.matrix}` : ''}" title={m.title} tall data-source={m.id}>
			{#if m.status !== 'ok'}
				<div class="muted">Not published yet: {m.reason}</div>
			{:else if c}
				<div class="secondary">
					{c.label} · {shortDate(c.date)}
					{#if c.release}<span class="muted">(release {c.release})</span>{/if}
				</div>
				<Sparkline values={c.spark} label="{c.sparkLabel}, newest cycle" />
				<div class="muted small">{c.sparkLabel}, newest cycle</div>
				{#if c.badge}<div class="state small">
						{#if c.badge.cls}<span class="swatch {c.badge.cls}"></span>{/if}{c.badge.text}
					</div>{/if}
			{:else if !err}
				<div class="muted">loading…</div>
			{/if}
		</Card>
	{/each}
</div>
