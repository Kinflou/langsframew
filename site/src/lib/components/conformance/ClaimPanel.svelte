<script lang="ts">
	// The claim opened in a matrix: what its source reported at version `vi`, the regressions acknowledged, and how its
	// verdict changed.
	import type { UrlState } from '#lib/url.svelte.ts';
	import { cellKey, changesOf, versionKey, type Column, type MatrixData } from '#lib/conformance.ts';
	import { shortDate } from '#lib/format.ts';
	import { featureHref } from '#lib/links.ts';
	import AckLink from './AckLink.svelte';
	import ClaimDetail from './ClaimDetail.svelte';
	import VerdictChange from './VerdictChange.svelte';

	let {
		matrix,
		m,
		c,
		feat,
		vi,
		url
	}: { matrix: string; m: MatrixData; c: Column; feat: string; vi: number | null; url: UrlState } = $props();

	let versions = $derived(c.s.index.versions);
	let acks = $derived((c.s.index.ledger ?? []).filter((e) => e.subject === c.subject && e.feature === feat));
	$effect(() => void c.s.loadAll()); // the changes need every version
</script>

{#snippet version(at: number)}
	<button class="link" onclick={() => url.set({ at: versionKey(c.s, at) })}>{versions[at].label}</button>
{/snippet}

<section class="panel" data-testid="cell-detail">
	<div class="row head">
		<h2>{feat} · {c.title}{vi !== null ? ` at ${versions[vi].label}` : ''}</h2>
		<span class="row">
			<a href={featureHref(matrix, feat)}>every column →</a>
			<button onclick={() => url.set({ cell: null })}>close</button>
		</span>
	</div>
	{#if vi === null}
		<p class="muted">Nothing published yet at this version.</p>
	{:else}
		{#key `${vi}/${cellKey(c, feat)}`}
			<ClaimDetail {m} {c} {feat} {vi} open={(id) => url.set({ cell: cellKey(c, id) })} />
		{/key}
	{/if}
	{#if acks.length}
		<h2>Acknowledged</h2>
		<ul data-testid="acknowledged">
			{#each acks as a, j (j)}
				<li>
					{#if a.version !== null}{@render version(a.version)}{:else}<span class="muted">
							not measured yet
						</span>{/if}
					<span>{a.reason ?? 'no reason given'} (<AckLink ack={a} src={c.s} />)</span>
				</li>
			{/each}
		</ul>
	{/if}
	<h2>Verdict changes</h2>
	<ol>
		{#each changesOf(c, feat) as t (t.vi)}
			<li>
				{@render version(t.vi)}
				<span class="muted">{shortDate(versions[t.vi].date)}</span>
				<VerdictChange from={t.from} to={t.to} />
			</li>
		{/each}
	</ol>
</section>

<style>
	.head {
		justify-content: space-between;
	}
	.head h2 {
		margin: 0;
	}
	ul,
	ol {
		padding-left: 18px;
	}
	li {
		display: flex;
		gap: 10px;
		align-items: center;
		flex-wrap: wrap;
	}
</style>
