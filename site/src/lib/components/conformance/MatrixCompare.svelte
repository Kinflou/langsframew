<script lang="ts">
	// What changed in a matrix between the versions `?a=` and `?b=`: a claim's verdict, and the cases that prove it.
	import type { ConformanceShard, Value } from '#lib/dataset.ts';
	import type { UrlState } from '#lib/url.svelte.ts';
	import { loadVersions, valueAt, versionsAt, type MatrixData } from '#lib/conformance.ts';
	import { markCompared } from '#lib/perf.ts';
	import { labelOf } from '#lib/pick.ts';
	import type { Source } from '#lib/source.svelte.ts';
	import PickPair from '#lib/components/shared/PickPair.svelte';
	import VirtualTable from '#lib/components/shared/VirtualTable.svelte';
	import Verdict from './Verdict.svelte';

	let { m, url }: { m: MatrixData; url: UrlState } = $props();

	/** One version of the two: each source's, and their shards once loaded, null for one that has none or didn't load. */
	interface Side {
		vs: (number | null)[];
		shards: (ConformanceShard | null)[];
	}
	let a = $derived(versionsAt(m, url.get('a')));
	let b = $derived(versionsAt(m, url.get('b')));
	let read = $state.raw<{ a: Side; b: Side } | null>(null);
	$effect(() => {
		let current = true;
		const side = async (vs: (number | null)[]): Promise<Side> => {
			loadVersions(m, vs);
			const shard = async (s: Source<'conformance'>, vi: number | null) => (vi === null ? null : s.tryShard(vi));
			return { vs, shards: await Promise.all(m.srcs.map((s, k) => shard(s, vs[k]))) };
		};
		void Promise.all([side(a), side(b)]).then(([a, b]) => current && (read = { a, b }));
		return () => (current = false);
	});

	interface Diff {
		col: string;
		feat: string;
		a: Value;
		b: Value;
		added: string[];
		removed: string[];
	}
	let diffs = $derived.by(() => {
		const out: Diff[] = [];
		const sides = read?.a.vs === a && read.b.vs === b ? [read.a, read.b] : null;
		for (const c of m.columns) {
			// A side that has a version whose shard didn't load says nothing about its cases.
			const shards = sides?.every((x) => x.vs[c.k] === null || x.shards[c.k])
				? sides.map((x) => x.shards[c.k])
				: [];
			for (const f of m.rows) {
				if (!c.rows.has(f.id)) continue;
				const [va, vb] = [a, b].map((vs) => valueAt(c, f.id, vs[c.k]));
				if (va === undefined || vb === undefined) continue;
				const [pa, pb] = [0, 1].map((i) => new Set(shards[i]?.subjects[c.subject]?.[f.id]?.proven_by));
				const added = [...pb].filter((x) => !pa.has(x));
				const removed = [...pa].filter((x) => !pb.has(x));
				if (va !== vb || added.length || removed.length)
					out.push({ col: c.title, feat: f.title, a: va, b: vb, added, removed });
			}
		}
		return out;
	});
	$effect(() => {
		void diffs;
		markCompared();
	});
</script>

<PickPair items={m.items} {url} />
<p class="muted">
	Cells whose verdict or proving cases changed between {labelOf(m.items, url.get('a'))} and {labelOf(
		m.items,
		url.get('b')
	)}.
</p>
<div data-testid="delta-table">
	<VirtualTable
		rows={diffs}
		height={480}
		empty="No cell changed{m.srcs.some((s) => s.errors.size) ? ' in what loaded' : ''}."
	>
		{#snippet header()}<tr>
				<th>column</th><th>feature</th><th>A</th><th>B</th><th>cases added</th><th>cases removed</th>
			</tr>{/snippet}
		{#snippet row(d: Diff)}
			<tr>
				<td>{d.col}</td>
				<td>{d.feat}</td>
				<td><span class="state"><Verdict v={d.a} none="–" /></span></td>
				<td><span class="state"><Verdict v={d.b} none="–" /></span></td>
				<td title={d.added.join(', ')}>{d.added.length ? '+ ' + d.added.join(', ') : ''}</td>
				<td title={d.removed.join(', ')}>{d.removed.length ? '− ' + d.removed.join(', ') : ''}</td>
			</tr>
		{/snippet}
	</VirtualTable>
</div>
