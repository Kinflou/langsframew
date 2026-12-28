<script lang="ts">
	// A matrix at one version, `?at=`: each column's verdict on each feature, the claim opened by `?cell=`, and each
	// column's history.
	import type { SvelteSet } from 'svelte/reactivity';
	import type { UrlState } from '#lib/url.svelte.ts';
	import {
		cellKey, columnId, countable, flagsAt, groupsOf, listedAt, loadVersions, tally, valueAt, versionKey, versionsAt,
		type Column, type MatrixData
	} from '#lib/conformance.ts';
	import { featureHref, sourceHref } from '#lib/links.ts';
	import type { Source } from '#lib/source.svelte.ts';
	import Commit from '#lib/components/shared/Commit.svelte';
	import PinnedScroll from '#lib/components/shared/PinnedScroll.svelte';
	import VersionPicker from '#lib/components/shared/VersionPicker.svelte';
	import Axes from './Axes.svelte';
	import ClaimPanel from './ClaimPanel.svelte';
	import Kept from './Kept.svelte';
	import Rollup from './Rollup.svelte';
	import Tile from './Tile.svelte';
	import VerdictHistory, { VERDICT_FILL } from './VerdictHistory.svelte';

	let {
		matrix,
		m,
		alone,
		folded,
		url
	}: {
		matrix: string;
		m: MatrixData;
		/** Whether it is of one implementation only. */
		alone: boolean;
		/** Folded groups, by name, and parents, by `f:<id>`. */
		folded: SvelteSet<string>;
		url: UrlState;
	} = $props();

	// While the slider is dragged its version shows at once; the URL follows on release,
	// so a drag leaves one history entry.
	let scrub = $state<number | null>(null);
	let at = $derived((scrub !== null ? m.items[scrub]?.key : null) ?? url.get('at') ?? m.items.at(-1)?.key ?? null);
	/** Each source's version there: every source at its newest one published by then. */
	let vs = $derived(versionsAt(m, at));
	$effect(() => loadVersions(m, vs));

	// Those a source doesn't list at the version shown are left out: a renamed subject's old column, say.
	let columns = $derived(
		m.columns.filter((c) => {
			const vi = vs[c.k];
			return vi === null || listedAt(c, vi);
		})
	);
	let hasAxes = $derived(columns.some((c) => c.axes.length));
	// Header spans: neighbouring columns of one name share it, each showing only its axes.
	let spans = $derived.by(() => {
		const out: { c: Column; n: number }[] = [];
		for (const c of columns) {
			const last = out.at(-1);
			if (last?.c.name === c.name && last.c.s === c.s) last.n++;
			else out.push({ c, n: 1 });
		}
		return out;
	});

	// The catalog's features, plus any other (a renamed or dropped one, from older reports) that a column has a value
	// for there.
	let rows = $derived(m.rows.filter((f) => !f.retired || columns.some((c) => valueAt(c, f.id, vs[c.k]) !== null)));
	let counted = $derived(countable(rows));
	// Rows grouped as `groupOf` says, in catalog order; a catalog with one group is shown flat.
	// A group named after a feature has no heading of its own: that feature's row is one.
	let groups = $derived.by(() => {
		const all = groupsOf(m.catalog, rows);
		return all.map((g) => ({ ...g, heading: all.length > 1 && !g.feats.some((f) => f.id === g.name) }));
	});
	/** Whether a folded parent hides feature `f`. */
	function hidden(f: { parent: string | null }) {
		for (let p = f.parent; p; p = m.catalog[p]?.parent ?? null) if (folded.has(`f:${p}`)) return true;
		return false;
	}
	/** One implementation: the features whose verdict isn't the same in each of its columns. */
	let differing = $derived(
		alone && columns.length > 1
			? rows.filter((f) => new Set(columns.map((c) => valueAt(c, f.id, vs[c.k]) ?? null)).size > 1)
			: []
	);

	// Each column's tally at every loaded version (releases and the newest cycle at first),
	// on one y scale.
	let histories = $derived.by(() => {
		const ids = countable(m.rows);
		return columns.map((c) => {
			void c.s.rev;
			return c.s.index.versions.map((_, vi) => (c.s.hasVersion(vi) ? tally(c, ids, vi) : null));
		});
	});
	let historyMax = $derived(
		Math.max(
			1,
			...histories.flat().map((t) => (t ? [...t].reduce((n, [k, v]) => n + (k in VERDICT_FILL ? v : 0), 0) : 0))
		)
	);

	let cell = $derived.by(() => {
		const key = url.get('cell');
		if (!key) return null;
		const cut = key.indexOf('/');
		const c = m.columns.find((x) => columnId(x) === key.slice(0, cut));
		return c ? { c, feat: key.slice(cut + 1) } : null;
	});
</script>

{#snippet impl(name: string, s: Source)}
	{#if alone}{name}{:else}<a class="flink" href={sourceHref(s.index)}>{name}</a>{/if}
{/snippet}

{#snippet heads()}
	{#each columns as c (columnId(c))}
		<th>
			<span class="colhead">
				{#if hasAxes}<Axes axes={c.axes} />{:else}{@render impl(c.name, c.s)}{/if}
				<Kept {c} vi={vs[c.k]} />
				<Rollup tally={tally(c, counted, vs[c.k])} />
			</span>
		</th>
	{/each}
{/snippet}

{#snippet fold(key: string, what: string)}
	{const shut = $derived(folded.has(key))}
	<button
		class="fold"
		aria-expanded={!shut}
		aria-label="{shut ? 'show' : 'hide'} {what}"
		onclick={() => (shut ? folded.delete(key) : folded.add(key))}
	>
		<span class="caret">▾</span>
	</button>
{/snippet}

<div class="at">
	<div class="row">
		<span>at</span>
		<VersionPicker name="at" items={m.items} value={at} onpick={(k) => url.set({ at: k })} />
		{#each m.srcs as s, k (s.index.id)}
			{#if vs[k] !== null}
				{const v = $derived(s.index.versions[vs[k]])}
				<span class="muted">
					{s.index.title}: {v.label} ·
					<Commit repo={s.index.repo_url} commit={v.commit} />
				</span>
			{:else}
				<span class="muted">{s.index.title}: nothing published yet</span>
			{/if}
		{/each}
	</div>
	<!-- on a line of its own, so nothing beside it moves the thumb while it's dragged -->
	<input
		class="scrub"
		type="range"
		aria-label="version"
		min="0"
		max={m.items.length - 1}
		value={m.items.findIndex((i) => i.key === at)}
		oninput={(e) => (scrub = +e.currentTarget.value)}
		onchange={(e) => {
			url.set({ at: m.items[+e.currentTarget.value].key });
			scrub = null;
		}}
	/>
</div>
{#if alone && columns.length > 1}
	<p class="secondary" data-testid="differing">
		{#if differing.length}
			Not the same in every column: {#each differing as f, i (f.id)}{#if i}{', '}{/if}<a
					href={featureHref(matrix, f.id)}
				>
					{f.title}
				</a>{/each}.
		{:else}
			Every feature has the same verdict in all {columns.length} columns.
		{/if}
	</p>
{/if}
<PinnedScroll>
	<table class="table matrix">
		<thead>
			<tr>
				<th class="pin" rowspan={hasAxes ? 2 : undefined}>feature</th>
				{#if hasAxes}
					{#each spans as { c, n }, j (j)}<th class="span" colspan={n}>{@render impl(c.name, c.s)}</th>{/each}
				{:else}{@render heads()}{/if}
			</tr>
			{#if hasAxes}<tr>{@render heads()}</tr>{/if}
		</thead>
		<tbody>
			{#each groups as g (g.name)}
				{#if g.heading}
					<tr class="grp">
						<th class="pin">
							{@render fold(g.name, `the features of ${g.name || 'other'}`)}{#if g.name}<a
									class="flink"
									href={featureHref(matrix, g.name)}
								>
									{g.name}
								</a>{:else}<strong> other </strong>{/if}{' '}<span class="muted">
								{countable(g.feats).length}
							</span>
						</th>
						{#each columns as c (columnId(c))}<td>
								<Rollup tally={tally(c, countable(g.feats), vs[c.k])} />
							</td>{/each}
					</tr>
				{/if}
				{#if !folded.has(g.name)}
					{#each g.feats.filter((f) => !hidden(f)) as f (f.id)}
						<tr class={{ retired: f.retired, grp: f.id === g.name }}>
							<th
								class="pin"
								style:padding-left="{8 + 16 * (f.depth + Number(g.heading)) + (f.parts ? 0 : 16)}px"
								title={f.description}
							>
								{#if f.parts}{@render fold(`f:${f.id}`, `the parts of ${f.title}`)}{/if}<a
									class="flink"
									href={featureHref(matrix, f.id)}
								>
									{f.title}
								</a>{#if f.optional}<span class="opt"> optional </span>{/if}
							</th>
							{#each columns as c (columnId(c))}
								{const v = $derived(valueAt(c, f.id, vs[c.k]))}
								{const level = $derived(valueAt(c, f.id, vs[c.k], 'level'))}
								{const flags = $derived(flagsAt(c, f.id, vs[c.k]))}
								{const label = $derived(
									`${f.title}, ${c.title}: ${[v ?? 'not listed', ...(level ? [level] : []), ...flags].join(', ')}`
								)}
								<td>
									<button
										class={['cellbtn', { open: cell?.c === c && cell?.feat === f.id }]}
										onclick={() => url.set({ cell: cellKey(c, f.id) })}
										title={label}
										aria-label={label}
									>
										<Tile {v} {flags} />
									</button>
								</td>
							{/each}
						</tr>
					{/each}
				{/if}
			{/each}
		</tbody>
	</table>
</PinnedScroll>

{#if cell}<ClaimPanel {matrix} {m} c={cell.c} feat={cell.feat} vi={vs[cell.c.k]} {url} />{/if}

<div class="histories">
	{#each columns as c, j (columnId(c))}
		<VerdictHistory
			title={c.name}
			axes={c.axes}
			versions={c.s.index.versions}
			counts={histories[j]}
			max={historyMax}
			at={vs[c.k]}
			onpick={(vi) => url.set({ at: versionKey(c.s, vi) })}
		/>
	{/each}
</div>

<style>
	.matrix thead th.span {
		border-bottom: 1px solid var(--axis);
		padding-top: 6px;
	}
	.grp .flink {
		font-weight: 600;
	}
	.fold {
		border: 0;
		background: none;
		padding: 0 6px 0 0;
	}
	.opt {
		margin-left: 6px;
		font-size: 11px;
		color: var(--text-muted);
	}
	/* No longer in the catalog: shown while a version has a claim on it. */
	.matrix tr.retired {
		opacity: 0.55;
	}
	.matrix .grp th,
	.matrix .grp td {
		padding-top: 8px;
		background: var(--surface-2);
	}
	.caret {
		display: inline-block;
		width: 10px;
		color: var(--text-muted);
		transition: transform 0.12s;
	}
	[aria-expanded='false'] > .caret {
		transform: rotate(-90deg);
	}
	.colhead {
		display: inline-grid;
		gap: 3px;
		justify-items: center;
	}
	.at {
		position: sticky;
		top: var(--header, 0px);
		z-index: 2;
		margin-bottom: 12px;
		padding: 2px 0 8px;
		background: var(--page);
		border-bottom: 1px solid var(--border);
	}
	.scrub {
		display: block;
		width: 100%;
		margin: 0;
		accent-color: var(--text-secondary);
	}
	.histories {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
		gap: 12px;
		margin: 12px 0;
	}
	.cellbtn {
		display: inline-flex;
		border: 0;
		background: none;
		padding: 2px;
		border-radius: 6px;
	}
	.cellbtn.open {
		outline: 2px solid var(--text-primary);
	}
</style>
