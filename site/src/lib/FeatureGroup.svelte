<script lang="ts" module>
	import type { Feature } from './data.svelte';

	/** The ids of `catalog` in `group`, as the matrix groups them: by id, a part by its outermost parent's. */
	export function membersOf(catalog: Record<string, Feature>, group: string): string[] {
		return Object.keys(catalog).filter((id) => {
			let root = id;
			for (let p = catalog[id].parent; p && catalog[p]; p = catalog[p].parent) root = p;
			return root.startsWith(`${group}/`);
		});
	}
</script>

<script lang="ts">
	// A group of features (`/conformance/<matrix>/<group>/`, when no feature has that id):
	// each column's newest verdict on each, their counts, and how they moved.
	import Flags from './Flags.svelte';
	import { provenOf } from './VerdictHistory.svelte';
	import { FLAG_NAMES, VERDICTS, featureHref, parseSubject, shortDate, under, type Source, type Value } from './data.svelte';

	let { matrix, catalog, members, srcs }: { matrix: string; catalog: Record<string, Feature>; members: string[]; srcs: Source[] } = $props();

	interface Column {
		s: Source;
		subject: string;
		title: string;
		/** feature → the metric index of each of its rows (`state`, `verdict`, flags) */
		rows: Map<string, Record<string, number>>;
	}
	let columns = $derived.by(() => {
		const mine = new Set(members);
		const out: Column[] = [];
		for (const s of srcs) {
			const by = new Map<string, Column>();
			s.index.metrics.forEach((m, i) => {
				const cut = m.key.indexOf('/');
				const subject = m.key.slice(0, cut);
				const feat = m.key.slice(cut + 1);
				if (!mine.has(feat)) return;
				let c = by.get(subject);
				if (!c) by.set(subject, (c = { s, subject, title: '', rows: new Map() }));
				c.rows.set(feat, { ...c.rows.get(feat), [m.metric]: i });
			});
			out.push(...by.values());
		}
		// A name two sources share gets its source's title.
		const name = (c: Column) => parseSubject(c.subject).name;
		for (const c of out) {
			const shared = out.some((d) => d.s !== c.s && name(d) === name(c));
			c.title = [shared ? `${name(c)} (${c.s.index.title})` : name(c), ...parseSubject(c.subject).axes.map(([, v]) => v)].join(' · ');
		}
		return out;
	});

	function at(c: Column, feat: string, vi: number, metric?: string): Value | undefined {
		const r = c.rows.get(feat);
		const i = metric ? r?.[metric] : (r?.verdict ?? r?.state);
		if (i === undefined) return null;
		void c.s.rev;
		return c.s.columns[i][vi];
	}
	const now = (c: Column, feat: string) => at(c, feat, c.s.latest());
	const flagsOf = (c: Column, feat: string) => FLAG_NAMES.filter((f) => at(c, feat, c.s.latest(), f) === true);
	const titleOf = (id: string) => (catalog[id].title ?? id).replaceAll('`', '');

	// A retired feature comes last, and only while a column still claims it.
	let shown = $derived([
		...members.filter((id) => !catalog[id].retired),
		...members.filter((id) => catalog[id].retired && columns.some((c) => (now(c, id) ?? null) !== null))
	]);
	// Counted as on the matrix: neither the retired, nor parents, whose parts are.
	let parents = $derived(new Set(Object.values(catalog).map((f) => f.parent)));
	let counted = $derived(members.filter((id) => !catalog[id].retired && !parents.has(id)));
	function tally(c: Column) {
		const n = new Map<string, number>();
		for (const id of counted) {
			const v = String(now(c, id) ?? 'none');
			if (v !== 'n/a') n.set(v, (n.get(v) ?? 0) + 1);
		}
		return n;
	}
	const totalOf = (t: Map<string, number>) => [...t.values()].reduce((a, b) => a + b, 0);
	const restOf = (t: Map<string, number>) =>
		[...VERDICTS.filter((v) => v !== 'proven' && t.has(v)).map((v) => `${t.get(v)} ${v}`), ...(t.has('none') ? [`${t.get('none')} not listed`] : [])].join(', ');

	function matrixHref(c: Column, feat: string, vi?: number) {
		const q = new URLSearchParams();
		if (vi !== undefined) q.set('at', `${c.s.index.id}:${c.s.index.versions[vi].label}`);
		q.set('cell', `${c.s.index.id}.${c.subject}/${feat}`);
		return `${under(`/conformance/${matrix}/`)}?${q}`;
	}

	// Every verdict change, newest first; a feature's first listing isn't one.
	let changes = $derived.by(() => {
		const out: { c: Column; feat: string; vi: number; from: Value; to: Value; date: string }[] = [];
		for (const c of columns)
			for (const feat of c.rows.keys()) {
				let prev: Value = null;
				let seen = false;
				c.s.index.versions.forEach((ver, vi) => {
					const v = at(c, feat, vi);
					if (v === undefined || (!seen && v === null)) return;
					if (seen && v !== prev) out.push({ c, feat, vi, from: prev, to: v, date: ver.date });
					prev = v;
					seen = true;
				});
			}
		return out.sort((a, b) => (a.date < b.date ? 1 : a.date > b.date ? -1 : 0));
	});
	const FIRST = 50;
	let all = $state(false);
	// Until every version is loaded, a change may be dated late or missing.
	let complete = $derived(srcs.every((s) => (void s.rev, s.index.cycles.every((_, ci) => s.cycleLoaded(ci)))));
</script>

{#snippet verdict(v: Value | undefined)}<span class="swatch s-{v ?? 'none'}"></span>{v ?? 'not listed'}{/snippet}

<section>
	<h2>Support</h2>
	{#if columns.length}
		<div class="scroll">
			<table data-testid="group-support">
				<thead>
					<tr><th>feature</th>{#each columns as c (`${c.s.index.id}.${c.subject}`)}<th>{c.title}<div class="muted small">{c.s.index.versions[c.s.latest()].label}</div></th>{/each}</tr>
				</thead>
				<tbody>
					<tr class="total">
						<th>{counted.length} {counted.length === 1 ? 'feature' : 'features'}</th>
						{#each columns as c (`${c.s.index.id}.${c.subject}`)}
							{@const t = tally(c)}
							<td>{provenOf(t)} of {totalOf(t)} proven<div class="muted small">{restOf(t)}</div></td>
						{/each}
					</tr>
					{#each shown as id (id)}
						{@const f = catalog[id]}
						<tr>
							<th class:part={f.parent}>
								<a href={featureHref(matrix, id)}>{titleOf(id)}</a>{#if f.optional || f.retired}{' '}<span class="muted small">{f.retired ? 'retired' : 'optional'}</span>{/if}
							</th>
							{#each columns as c (`${c.s.index.id}.${c.subject}`)}
								<td><a class="state" href={matrixHref(c, id)}>{@render verdict(now(c, id))}<Flags flags={flagsOf(c, id)} /></a></td>
							{/each}
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{:else}
		<ul>
			{#each shown as id (id)}<li><a href={featureHref(matrix, id)}>{titleOf(id)}</a></li>{/each}
		</ul>
		<p class="muted">No column claims any of them yet.</p>
	{/if}
</section>

{#if columns.length}
	<section>
		<h2>Changes</h2>
		{#if !complete}
			<p class="muted">loading…</p>
		{:else if changes.length}
			<p class="muted">Every time a verdict changed, newest first; a version opens the claim on the matrix.</p>
			<ol class="timeline" data-testid="group-changes">
				{#each all ? changes : changes.slice(0, FIRST) as t (`${t.c.s.index.id}.${t.c.subject}.${t.feat}.${t.vi}`)}
					<li>
						<span class="muted">{shortDate(t.date)}</span>
						<a href={matrixHref(t.c, t.feat, t.vi)}>{t.c.s.index.versions[t.vi].label}</a>
						<span>{titleOf(t.feat)}</span>
						<span class="muted">{t.c.title}</span>
						<span class="state">{@render verdict(t.from)}</span> →
						<span class="state">{@render verdict(t.to)}</span>
					</li>
				{/each}
			</ol>
			{#if !all && changes.length > FIRST}<button onclick={() => (all = true)}>show all {changes.length}</button>{/if}
		{:else}
			<p class="muted">No verdict has changed.</p>
		{/if}
	</section>
{/if}

<style>
	.small {
		font-size: 12px;
	}
	.scroll {
		overflow-x: auto;
		border: 1px solid var(--border);
		border-radius: 6px;
		background: var(--surface-1);
	}
	table {
		width: 100%;
		border-collapse: collapse;
	}
	th,
	td {
		text-align: left;
		vertical-align: top;
		padding: 4px 8px;
		border-bottom: 1px solid var(--grid);
		font-weight: normal;
	}
	thead th {
		background: var(--surface-2);
		font-weight: 600;
		white-space: nowrap;
	}
	thead .small {
		font-weight: normal;
	}
	.total > * {
		font-weight: 600;
	}
	.total .small {
		font-weight: normal;
	}
	th.part {
		padding-left: 24px;
	}
	td .state {
		color: inherit;
		text-decoration: none;
	}
	td .state:hover {
		text-decoration: underline;
	}
	.timeline {
		max-height: 480px;
		overflow: auto;
		padding: 0;
		list-style: none;
	}
	.timeline li {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 10px;
		align-items: baseline;
		padding: 3px 0;
		border-bottom: 1px solid var(--grid);
	}
</style>
