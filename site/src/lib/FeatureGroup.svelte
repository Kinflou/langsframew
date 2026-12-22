<script lang="ts">
	// A group of features (`/conformance/<matrix>/<group>/`, when no feature has that id):
	// each column's newest verdict on each, their counts, and how they moved.
	import Flags from './Flags.svelte';
	import Verdict from './Verdict.svelte';
	import { changesOf, columnId, columnsOf, countable, flagsAt, matrixHref, parentsIn, provenOf, tally, titleIn, totalOf, valueAt, type Catalog, type Column } from './conformance';
	import { VERDICTS, featureHref, shortDate, type Source } from './data.svelte';

	let { matrix, catalog, members, srcs }: { matrix: string; catalog: Catalog; members: string[]; srcs: Source[] } = $props();

	// Named as on the matrix, then those with a claim about any of them.
	let columns = $derived(columnsOf(srcs).filter((c) => members.some((id) => c.rows.has(id))));
	const now = (c: Column, feat: string) => valueAt(c, feat, c.s.latest());
	const titleOf = (id: string) => titleIn(catalog, id);

	// A retired feature comes last, and only while a column still claims it.
	let shown = $derived([
		...members.filter((id) => !catalog[id].retired),
		...members.filter((id) => catalog[id].retired && columns.some((c) => (now(c, id) ?? null) !== null))
	]);
	let counted = $derived.by(() => {
		const parents = parentsIn(catalog);
		return countable(members.map((id) => ({ id, retired: catalog[id].retired, parts: parents.has(id) })));
	});
	const restOf = (t: Map<string, number>) =>
		[...VERDICTS.filter((v) => v !== 'proven' && t.has(v)).map((v) => `${t.get(v)} ${v}`), ...(t.has('none') ? [`${t.get('none')} not listed`] : [])].join(', ');

	// Every verdict change, newest first; a feature's first listing isn't one.
	let changes = $derived.by(() => {
		const out = columns.flatMap((c) =>
			members.flatMap((feat) =>
				changesOf(c, feat)
					.filter((x) => x.from !== undefined)
					.map((x) => ({ ...x, c, feat, date: c.s.index.versions[x.vi].date }))
			)
		);
		return out.sort((a, b) => (a.date < b.date ? 1 : a.date > b.date ? -1 : 0));
	});
	const FIRST = 50;
	let all = $state(false);
	// Until every version is loaded, a change may be dated late or missing.
	let complete = $derived(srcs.every((s) => (void s.rev, s.index.cycles.every((_, ci) => s.cycleLoaded(ci)))));
</script>

<section>
	<h2>Support</h2>
	{#if columns.length}
		<div class="scroll">
			<table data-testid="group-support">
				<thead>
					<tr><th>feature</th>{#each columns as c (columnId(c))}<th>{c.title}<div class="muted small">{c.s.index.versions[c.s.latest()].label}</div></th>{/each}</tr>
				</thead>
				<tbody>
					<tr class="total">
						<th>{counted.length} {counted.length === 1 ? 'feature' : 'features'}</th>
						{#each columns as c (columnId(c))}
							{@const t = tally(c, counted, c.s.latest())}
							<td>{provenOf(t)} of {totalOf(t)} proven<div class="muted small">{restOf(t)}</div></td>
						{/each}
					</tr>
					{#each shown as id (id)}
						{@const f = catalog[id]}
						<tr>
							<th class:part={f.parent}>
								<a href={featureHref(matrix, id)}>{titleOf(id)}</a>{#if f.optional || f.retired}{' '}<span class="muted small">{f.retired ? 'retired' : 'optional'}</span>{/if}
							</th>
							{#each columns as c (columnId(c))}
								<td><a class="state" href={matrixHref(matrix, c, id)}><Verdict v={now(c, id)} /><Flags flags={flagsAt(c, id, c.s.latest())} /></a></td>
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
				{#each all ? changes : changes.slice(0, FIRST) as t (`${columnId(t.c)}.${t.feat}.${t.vi}`)}
					<li>
						<span class="muted">{shortDate(t.date)}</span>
						<a href={matrixHref(matrix, t.c, t.feat, t.vi)}>{t.c.s.index.versions[t.vi].label}</a>
						<span>{titleOf(t.feat)}</span>
						<span class="muted">{t.c.title}</span>
						<span class="state"><Verdict v={t.from} /></span> →
						<span class="state"><Verdict v={t.to} /></span>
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
