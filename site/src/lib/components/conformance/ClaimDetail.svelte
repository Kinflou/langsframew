<script lang="ts">
	// What a source's report says about one claim at one version, or why it says nothing. It is of the claim it was
	// mounted with: another one takes another.
	import type { ConformanceShard, Locations, Parts } from '#lib/dataset.ts';
	import {
		FLAGS, measuredAt, testMatches, titleIn, valueAt, whyText, type Column, type MatrixData
	} from '#lib/conformance.ts';
	import { errText } from '#lib/load.ts';
	import { Loading } from '#lib/loading.svelte.ts';
	import { locationsAt } from '#lib/locations.svelte.ts';
	import { loadSource, type Source } from '#lib/source.svelte.ts';
	import CodeList from '#lib/components/shared/CodeList.svelte';
	import LoadErrors from '#lib/components/shared/LoadErrors.svelte';
	import LoadState from '#lib/components/shared/LoadState.svelte';
	import Flags from './Flags.svelte';
	import Kept from './Kept.svelte';
	import Tracking from './Tracking.svelte';
	import Verdict from './Verdict.svelte';

	let { m, c, feat, vi, open }: { m: MatrixData; c: Column; feat: string; vi: number; open: (feat: string) => void } =
		$props();

	/** The files of its fuzz targets, at the version its checks read, and of its benchmarks, at the newest. */
	let files = $state.raw<{ fuzz?: Locations; bench?: Locations }>({});
	/** The sources those are in, and why one's index didn't load. */
	let evidence = $state<Source[]>([]);
	let failed = $state<string[]>([]);
	async function loadFiles(kind: 'fuzz' | 'bench', id: string, shard: ConformanceShard) {
		try {
			const s = await loadSource(id, kind);
			evidence.push(s);
			const read = kind === 'fuzz' ? shard.evidence.fuzz : null;
			const at = read ? s.index.versions.findIndex((v) => v.id === read) : s.latest();
			if (at < 0) return;
			const found = await locationsAt(s, at);
			files = { ...files, [kind]: found };
		} catch (e) {
			failed.push(errText(e));
		}
	}

	const report = new Loading(async () => {
		const { s, subject } = c;
		const id = feat;
		const shard = await s.shard(vi);
		for (const kind of ['fuzz', 'bench'] as const) {
			const from = s.index.evidence[kind];
			if (from && m.published.has(from)) void loadFiles(kind, from, shard);
		}
		const role = shard.roles[subject];
		return {
			claim: shard.subjects[subject]?.[id],
			/** The version its column was checked against, when it says. */
			against: shard.against[subject],
			/** The role its column fills, when it names one. */
			role: role ? (s.index.roles[role] ?? { title: role, description: undefined, features: null }) : null,
			/** Its counted parts, when its feature is a parent. */
			parts: shard.parts?.[subject]?.[id],
			locs: shard.locations
		};
	});

	let verdict = $derived(valueAt(c, feat, vi));
	let info = $derived(m.catalog[feat]);
</script>

{#snippet partsOf(p: Parts)}
	<dt>parts</dt>
	<dd>
		{p.proven.length} of {p.proven.length + p.missing.length} proven
		<div class="muted small">
			optional parts, and those newer than the version checked against or outside the column's role, don't count
		</div>
		{#if p.missing.length}
			<div class="small">
				not proven: {#each p.missing as id, i (id)}{#if i}{', '}{/if}<button
						class="link"
						onclick={() => open(id)}
					>
						{titleIn(m.catalog, id)}
					</button>{/each}
			</div>
		{/if}
	</dd>
{/snippet}

<LoadState of={report} />
{#if report.value}
	{const { claim, against, role, parts, locs } = $derived(report.value)}
	{#if claim}
		<dl>
			<dt>verdict</dt>
			<dd class="state"><Verdict v={verdict} none="–" /></dd>
			{#if measuredAt(c, vi)}<dt>measured at</dt>
				<dd>
					<Kept {c} {vi} />
					<span class="muted">(kept: this version has no newer result for this column)</span>
				</dd>{/if}
			{#if against}<dt>checked against</dt>
				<dd>{against}</dd>{/if}
			{#if role}<dt>role</dt>
				<dd title={role.description}>{role.title}</dd>{/if}
			{#each Object.entries(claim.flags ?? {}) as [fl, ids] (fl)}
				<dt>{fl}</dt>
				<dd>
					<span class="state"><Flags flags={[fl]} />{FLAGS[fl as keyof typeof FLAGS]?.text ?? ''}</span>
					{#if ids?.length}<div class="small"><CodeList {ids} {locs} /></div>{/if}
				</dd>
			{/each}
			{#if info?.tests}
				{const tests = $derived(info.tests)}
				{const required = (t: string) => tests.some((p) => testMatches(p, t))}
				{const failing = $derived((claim.failing ?? []).filter(required))}
				{const passed = $derived((claim.proven_by ?? []).filter((t) => !failing.includes(t) && required(t)))}
				{const absent = $derived(claim.absent ?? [])}
				<dt>tests</dt>
				<dd>
					{passed.length + failing.length + absent.length} required: {passed.length} passed, {failing.length}
					failing, {absent.length} absent
					<div class="muted small">the catalog's: <CodeList ids={tests} /></div>
				</dd>
				{#if absent.length}<dt>absent</dt>
					<dd><CodeList ids={absent} {locs} /></dd>{/if}
			{/if}
			{#if parts}{@render partsOf(parts)}{/if}
			<dt>state</dt>
			<dd>{claim.state ?? '–'}</dd>
			<dt>level</dt>
			<dd>
				{claim.level ?? '–'}{#if info?.requires}{' '}<span class="muted">(proven at {info.requires})</span>{/if}
				{#if claim.lowered}<div class="lowered">
						claimed {claim.lowered.from}; {claim.lowered.level} not reached: {whyText(claim.lowered)}
					</div>{/if}
			</dd>
			<dt>proven by</dt>
			<dd><CodeList ids={claim.proven_by} {locs} /></dd>
			<dt>fuzzed by</dt>
			<dd><CodeList ids={claim.fuzzed_by} locs={files.fuzz} /></dd>
			<dt>benched by</dt>
			<dd><CodeList ids={claim.benched_by} locs={files.bench} /></dd>
			<dt>note</dt>
			<dd>{claim.note ?? '–'}</dd>
			<dt>tracking</dt>
			<dd>
				{#if claim.tracking}<Tracking text={claim.tracking} />{:else}–{/if}
			</dd>
			<dt>failing</dt>
			<dd><CodeList ids={claim.failing} {locs} /></dd>
		</dl>
	{:else if role?.features && !role.features.includes(feat)}
		<p class="muted">
			{#if verdict === 'regressed'}
				regressed: proven before this column took the role <strong title={role.description}>
					{role.title}
				</strong>, which leaves this feature out. Acknowledge the drop in the ledger to make it n/a.
			{:else}
				n/a: outside this column's role, <strong title={role.description}>{role.title}</strong>.
			{/if}
		</p>
	{:else if verdict === 'n/a'}
		<p class="muted">n/a: added after {against}, the version this column was checked against.</p>
	{:else if parts}
		<dl>
			<dt>verdict</dt>
			<dd class="state">
				<Verdict v={verdict} none="–" /><span class="muted">(from its parts: no claim of its own)</span>
			</dd>
			{@render partsOf(parts)}
		</dl>
	{:else}
		<p class="muted">Not listed at this version.</p>
	{/if}
{/if}
{#each failed as e (e)}<p class="error">{e}</p>{/each}
<LoadErrors srcs={evidence} />

<style>
	dl {
		display: grid;
		grid-template-columns: max-content 1fr;
		gap: 4px 12px;
	}
	dt {
		color: var(--text-muted);
	}
	dd {
		margin: 0;
	}
	.lowered {
		color: var(--serious);
		font-size: 12px;
	}
</style>
