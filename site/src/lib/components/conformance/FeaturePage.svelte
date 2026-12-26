<script lang="ts">
	// /conformance/<matrix>/<feature>/: one feature of a matrix across every column on
	// it. What proves it, each column's claim at its newest version with the tests behind
	// it, the fuzz targets and benchmarks it names (DATA.md "Evidence"), how the verdicts
	// moved, the components that claim it and the acknowledged drops. An id that is only
	// the first part of features' ids gets their group's page (FeatureGroup).
	import { locationsAt } from '#lib/locations.svelte.ts';
	import Tracking from './Tracking.svelte';
	import AckLink from './AckLink.svelte';
	import { onMount, untrack } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import Code from '#lib/components/shared/Code.svelte';
	import LoadErrors from '#lib/components/shared/LoadErrors.svelte';
	import Tests from './Tests.svelte';
	import Flags from './Flags.svelte';
	import FeatureGroup from './FeatureGroup.svelte';
	import Verdict from './Verdict.svelte';
	import VerdictStrip from '#lib/components/chart/VerdictStrip.svelte';
	import type {
		Claim, ComponentInfo, ConformanceShard, Feature, Locations, Unpublished, Value
	} from '#lib/dataset.ts';
	import { featureHref, under } from '#lib/links.ts';
	import { errText, loadMembers } from '#lib/load.ts';
	import { openSource, type Source } from '#lib/source.svelte.ts';
	import { fmtNum, shortDate } from '#lib/format.ts';
	import {
		whyText, catalogOf, changesOf, columnId, columnsOf, listedAt, loadMatrix, matrixHref, membersOf, titleIn,
		valueAt, type Column
	} from '#lib/conformance.ts';

	let { matrix, feature }: { matrix: string; feature: string } = $props();
	let srcs = $state<Source<'conformance'>[]>([]);
	let unpublished = $state<Unpublished[]>([]);
	let shards = $state<Record<string, ConformanceShard>>({});
	let components = $state<{ info: ComponentInfo; members: Record<string, string[]> }[]>([]);
	/** The sources the claims' evidence is in, by id. */
	let evSrcs = $state<Record<string, Source<'fuzz' | 'bench'>>>({});
	let err = $state('');
	/** What didn't load of the rest, and why. */
	let failed = $state<string[]>([]);
	let loaded = $state(false);

	onMount(() => {
		loadMatrix(
			untrack(() => matrix),
			(s) => {
				void s.loadAll(); // the history needs every version
				void s.tryShard(s.latest()).then((sh) => {
					if (sh) shards[s.index.id] = sh;
				});
			}
		)
			.then((x) => {
				({ srcs, unpublished, failed } = x);
				loaded = true;
				const fail = (e: unknown) => failed.push(errText(e));
				for (const kind of ['fuzz', 'bench'] as const)
					for (const id of new Set(srcs.map((s) => s.index.evidence[kind])))
						if (id && x.published.has(id)) openSource(id, kind).then((s) => (evSrcs[id] = s), fail);
				const all = x.manifest.components;
				const order = (c: { info: ComponentInfo }) => all.findIndex((y) => y.id === c.info.id);
				const ids = new Set(srcs.map((s) => s.index.id));
				for (const c of all.filter((c) => c.sources.some((sid) => ids.has(sid))))
					loadMembers(c).then(
						(members) =>
							(components = [...components, { info: c, members }].sort((a, b) => order(a) - order(b))),
						fail
					);
			})
			.catch((e) => (err = errText(e)));
	});

	// Columns: every subject, of every source on the matrix, with a claim about this feature.
	let columns = $derived(columnsOf(srcs).filter((c) => c.rows.has(feature)));
	/** Those their source's newest version still has; the others are only history. */
	let live = $derived(columns.filter((c) => listedAt(c, c.s.latest())));
	/** Every feature of the matrix's catalogs, by id. */
	let catalog = $derived(catalogOf(srcs));
	let info = $derived<Feature | undefined>(catalog[feature]);
	let title = $derived(titleIn(catalog, feature));
	let group = $derived(feature.includes('/') ? feature.slice(0, feature.indexOf('/')) : null);
	/** Its parts (DATA.md "Composition"), in catalog order. */
	let parts = $derived(Object.entries(catalog).filter(([, f]) => f.parent === feature));
	/** The features of the group it names, when it isn't a feature itself. */
	let members = $derived(info || columns.length ? [] : membersOf(catalog, feature));
	const titleOf = (id: string) => titleIn(catalog, id);

	const verdictAt = (c: Column, vi: number) => valueAt(c, feature, vi);
	/** The column's verdict at its newest version, and the version it has held it since. */
	function current(c: Column) {
		const vi = c.s.latest();
		const v = verdictAt(c, vi);
		let since = vi;
		while (since > 0 && verdictAt(c, since - 1) === v) since--;
		// `since` is only known once the versions before it are loaded.
		return { v, since: since > 0 && verdictAt(c, since - 1) === undefined ? null : since };
	}
	const hrefAt = (c: Column, vi?: number) => matrixHref(matrix, c, feature, vi);
	const claimOf = (c: Column): Claim | undefined => shards[c.s.index.id]?.subjects[c.subject]?.[feature];
	/** The column's role, when this feature is outside it. */
	const outsideRole = (c: Column) => {
		const role = c.s.index.roles[shards[c.s.index.id]?.roles[c.subject] ?? ''];
		return role && !info?.retired && !role.features.includes(feature) ? role : null;
	};
	const partsOf = (c: Column) => shards[c.s.index.id]?.parts?.[c.subject]?.[feature];

	// Each column's named evidence: fuzz targets at the version its checks read, and
	// benchmarks at their newest value.
	interface EvRow {
		c: Column;
		kind: 'fuzz' | 'bench';
		key: string;
		src: Source<'fuzz' | 'bench'> | undefined;
		vi: number | null;
		/** The reason the check gave for it, or null; undefined when no check read it. */
		reason: string | null | undefined;
	}
	let evidence = $derived.by(() => {
		const out: EvRow[] = [];
		for (const c of columns) {
			const claim = claimOf(c);
			const ev = c.s.index.evidence;
			if (!claim) continue;
			const fsrc = ev.fuzz ? evSrcs[ev.fuzz] : undefined;
			const fid = shards[c.s.index.id]?.evidence.fuzz;
			const fvi = fsrc && fid ? fsrc.index.versions.findIndex((v) => v.id === fid) : -1;
			// The check read these keys when the reported level reached a checked one.
			const levels = info?.levels ?? [];
			const at = levels.indexOf(claim.reported_level ?? '');
			const checked = at >= 0 && levels.slice(0, at + 1).some((l) => info?.checks?.[l]?.by === 'fuzz');
			for (const key of claim.fuzzed_by ?? []) {
				// Its own reason, else one about the whole check (`stale`, `no version`).
				const why =
					claim.lowered?.why.find((w) => w.key === key) ?? claim.lowered?.why.find((w) => w.key === null);
				out.push({
					c,
					kind: 'fuzz',
					key,
					src: fsrc,
					vi: fvi >= 0 ? fvi : null,
					reason: why ? why.reason : checked ? null : undefined
				});
			}
			const bsrc = ev.bench ? evSrcs[ev.bench] : undefined;
			for (const key of claim.benched_by ?? [])
				out.push({ c, kind: 'bench', key, src: bsrc, vi: null, reason: undefined });
		}
		return out;
	});
	// Each evidence source's locations, at the version its row shows: `<source id>:<version>`.
	let evLocs = $state<Record<string, Locations>>({});
	const evAt = (r: EvRow) => `${r.src?.index.id}:${r.vi ?? r.src?.latest()}`;
	$effect(() => {
		for (const r of evidence) {
			if (!r.src) continue;
			if (r.vi !== null) void r.src.loadVersion(r.vi);
			const at = evAt(r);
			if (!(at in evLocs)) void locationsAt(r.src, r.vi ?? r.src.latest()).then((x) => (evLocs[at] = x));
		}
	});
	/** A row's values: the fuzz target's or property's at its version, a benchmark's newest. */
	function evValues(r: EvRow): string {
		const s = r.src;
		if (!s) return '';
		void s.rev;
		const ms = s.index.metrics.map((m, i) => ({ m, i })).filter((x) => x.m.key === r.key);
		if (!ms.length) return 'not in the source';
		const val = (i: number): Value | undefined => {
			const col = s.columns[i];
			if (r.vi !== null) return col[r.vi];
			for (let vi = col.length - 1; vi >= 0; vi--) if (col[vi] !== undefined && col[vi] !== null) return col[vi];
			return null;
		};
		const shown =
			r.kind === 'fuzz' ? ms.filter((x) => ['verdict', 'executions', 'findings'].includes(x.m.metric)) : ms;
		// A benchmark with one metric needs no name for it.
		return shown
			.map((x) => (r.kind === 'bench' && ms.length === 1 ? '' : `${x.m.metric} `) + fmtNum(val(x.i)))
			.join(' · ');
	}
	function evHref(r: EvRow) {
		if (!r.src) return null;
		const base = under(`/${r.kind}/${r.src.index.id}/`);
		if (r.kind === 'fuzz') return base;
		const series = r.src.multiMetric
			? r.src.index.metrics.filter((m) => m.key === r.key).map((m) => `${r.key}~${m.metric}`)
			: [r.key];
		return `${base}?s=${series.map(encodeURIComponent).join(',')}`;
	}

	let strip = $derived(
		columns.map((c) => ({
			name: c.title,
			cells: c.s.index.versions.map((v, vi) => ({ v: verdictAt(c, vi), label: v.label, vi }))
		}))
	);
	function pick(vi: number, name: string) {
		const c = columns.find((x) => x.title === name);
		if (c) void goto(hrefAt(c, vi));
	}

	// Every column's verdict changes, newest first, from when it was first listed.
	let changes = $derived.by(() => {
		const out = columns.flatMap((c) => changesOf(c, feature).map((x) => ({ ...x, c })));
		const date = (x: (typeof out)[number]) => x.c.s.index.versions[x.vi].date;
		return out.sort((a, b) => (date(a) < date(b) ? 1 : date(a) > date(b) ? -1 : 0));
	});

	let claimedBy = $derived(
		components
			.map(({ info, members }) => ({
				info,
				cols: columns.filter((c) => members[c.s.index.id]?.includes(`${c.subject}/${feature}`))
			}))
			.filter((x) => x.cols.length)
	);
	let acks = $derived(
		srcs.flatMap((s) =>
			(s.index.ledger ?? [])
				.filter((e) => e.feature === feature)
				.map((a) => ({ a, s, col: columns.find((c) => c.s === s && c.subject === a.subject) }))
		)
	);
</script>

<svelte:head><title>{title} · {matrix} conformance · {page.data.site.title}</title></svelte:head>

<p class="muted crumbs">
	<a href={under('/conformance/')}>Conformance</a> /
	<a href={under(`/conformance/${matrix}/`)}>{matrix}</a>{#if info?.parent}{' '}/
		<a href={featureHref(matrix, info.parent)}>{titleOf(info.parent)}</a>{:else if group}{' '}/
		<a href={featureHref(matrix, group)}>{group}</a>{/if}
</p>
<h1>{title}</h1>
{#if !members.length}<p class="muted mono">
		{feature}{#if info?.optional}{' '}· optional: an implementation may leave it out{/if}{#if info?.retired}{' '}·
			retired: no longer in the catalog{/if}
	</p>{/if}
{#if info?.description}<p class="secondary">{info.description}</p>{/if}
{#if err}<p class="error">{err}</p>{/if}
{#each unpublished as u (u.id)}
	<p class="muted">{u.title}: not published yet ({u.reason})</p>
{/each}
{#each failed as f (f)}<p class="error">{f}</p>{/each}
<LoadErrors srcs={[...srcs, ...Object.values(evSrcs)]} />

{#if !loaded}
	{#if !err}<p class="muted">loading…</p>{/if}
{:else if members.length}
	<FeatureGroup {matrix} {catalog} {members} {srcs} />
{:else if !columns.length && !info}
	{#if !failed.length}<p class="muted">No feature "{feature}" on the {matrix} matrix.</p>{/if}
{:else}
	<section>
		<h2>What proves it</h2>
		{#if info?.levels}
			<ol class="ladder" aria-label="evidence levels, weakest first">
				{#each info.levels as l, i (l)}
					<li>
						{#if i}<span class="lt" aria-hidden="true">&lt;</span>{/if}<span
							class={['level', { req: l === info.requires }]}
						>
							{l}{#if info.checks?.[l]}<span class="by">{` · checked by ${info.checks[l].by}`}</span>{/if}
						</span>
					</li>
				{/each}
			</ol>
		{/if}
		<p class="secondary">
			{#if info?.requires}
				A supported claim is proven once its evidence reaches <strong>{info.requires}</strong>; below it, the
				claim is unproven.
			{:else}
				Any supported claim counts as proven{#if info?.levels}; the level records how far its evidence went{/if}.
			{/if}
			{#each Object.entries(info?.checks ?? {}) as [l, { by, within }] (l)}
				{' '}<strong>{l}</strong> is checked: a claim reaches it only when the {by} targets it names ran clean (and
				its properties pass) in its {by} source{#if within}, in a run no more than {within}
					{within === 1 ? 'day' : 'days'} older than the claim{/if}.
			{/each}
		</p>
	</section>

	{#if parts.length}
		<section>
			<h2>Parts</h2>
			<p class="secondary">
				Its verdict comes from its required parts, where a column doesn't claim it directly: proven when every
				one is, partial when some are. Optional parts are shown, but don't count.
			</p>
			<ul class="lines">
				{#each parts as [id, f] (id)}
					<li>
						<a href={featureHref(matrix, id)}>{titleOf(id)}</a><span class="muted mono small">
							{id}
						</span>{#if f.optional}<span class="muted small"> optional </span>{/if}
					</li>
				{/each}
			</ul>
		</section>
	{/if}

	<section>
		<h2>Support</h2>
		{#if live.length}
			<div class="scroll">
				<table class="claims">
					<thead>
						<tr><th>column</th><th>verdict</th><th>since</th><th>level</th><th>tests</th><th>note</th></tr>
					</thead>
					<tbody>
						{#each live as c (columnId(c))}
							{const cur = $derived(current(c))}
							{const lv = $derived(valueAt(c, feature, c.s.latest(), 'level'))}
							{const claim = $derived(claimOf(c))}
							{const acked = $derived(acks.some((x) => x.col === c))}
							<tr>
								<th>
									{c.name}{#each c.axes as [k, v] (k)}{' '}<span class="axis" title={k}>
											{v}
										</span>{/each}
									<div class="muted small">
										{c.s.index.title}
										{c.s.index.versions[c.s.latest()].label}
									</div>
								</th>
								<td>
									<a class="state" href={hrefAt(c)}>
										<Verdict v={cur.v} /><Flags flags={Object.keys(claim?.flags ?? {})} />
									</a>
									{#if acked}<div
											class="muted small"
											title="a drop of this claim is acknowledged in the ledger"
										>
											acknowledged
										</div>{/if}
									{#if outsideRole(c)}<div class="muted small" title={outsideRole(c)?.description}>
											outside its role, {outsideRole(c)?.title}
										</div>{/if}
									{#if partsOf(c)}
										{const p = $derived(partsOf(c)!)}
										<div
											class="muted small"
											title={p.missing.length
												? `not proven: ${p.missing.map(titleOf).join(', ')}`
												: undefined}
										>
											{p.proven.length} of {p.proven.length + p.missing.length} parts proven{claim
												? ''
												: ', no claim of its own'}
										</div>
									{/if}
								</td>
								<td class="muted">{cur.since === null ? '…' : c.s.index.versions[cur.since].label}</td>
								<td class={{ below: cur.v === 'unproven' }}>
									{lv ?? '–'}
									{#if claim?.lowered}<div class="small lowered" title={whyText(claim.lowered)}>
											claimed {claim.lowered.from} · {whyText(claim.lowered)}
										</div>{/if}
								</td>
								<td>
									<Tests {claim} locs={shards[c.s.index.id]?.locations} dash />
								</td>
								<td>
									{claim?.note ?? ''}
									{#if claim?.tracking}
										<div class="small">
											<Tracking text={claim.tracking} />
										</div>
									{/if}
									{#if !claim?.note && !claim?.tracking}<span class="muted">–</span>{/if}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{:else}
			<p class="muted">No column claims it yet.</p>
		{/if}
	</section>

	{#if evidence.length}
		<section>
			<h2>Evidence</h2>
			<p class="muted">
				The fuzz targets and benchmarks each column names for it; a fuzz target at the version its checks read.
				A key opens its file; its values, its chart.
			</p>
			<div class="scroll">
				<table class="claims">
					<thead>
						<tr><th>column</th><th>kind</th><th>key</th><th>values</th><th>check</th></tr>
					</thead>
					<tbody>
						{#each evidence as r (`${columnId(r.c)}.${r.kind}.${r.key}`)}
							{const href = $derived(evHref(r))}
							<tr>
								<th>{r.c.title}</th>
								<td>{r.kind === 'fuzz' ? 'fuzzed by' : 'benched by'}</td>
								<td><Code text={r.key} loc={evLocs[evAt(r)]?.[r.key]} /></td>
								<td class="mono small">
									{#if href}<a {href}>{evValues(r)}</a>{:else}{r.src
											? evValues(r)
											: `no ${r.kind} source`}{/if}{#if r.src && r.vi !== null}{' '}<span
											class="muted"
										>
											at {r.src.index.versions[r.vi].label}
										</span>{/if}
								</td>
								<td>
									{#if r.reason === undefined}<span class="muted">–</span>
									{:else if r.reason === null}<span class="state">
											<span class="swatch s-pass"></span>ok
										</span>
									{:else}<span class="state lowered">
											<span class="swatch s-fail"></span>{r.reason}
										</span>{/if}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</section>
	{/if}

	{#if columns.length}
		<section>
			<h2>History</h2>
			<p class="muted">Each column's verdict at every version, oldest first; a version opens it on the matrix.</p>
			<VerdictStrip rows={strip} onpick={pick} />
			<ol class="lines timeline">
				{#each changes as t (`${columnId(t.c)}.${t.vi}`)}
					{const v = $derived(t.c.s.index.versions[t.vi])}
					<li>
						<span class="muted">{shortDate(v.date)}</span>
						<a href={hrefAt(t.c, t.vi)}>{v.label}</a>
						<span>{t.c.title}</span>
						{#if t.from !== undefined}<span class="state"><Verdict v={t.from} /></span> →{/if}
						<span class="state"><Verdict v={t.to} /></span>
					</li>
				{/each}
			</ol>
		</section>
	{/if}

	{#if claimedBy.length}
		<section>
			<h2>Components</h2>
			<ul class="lines">
				{#each claimedBy as x (x.info.id)}
					<li>
						<a href={under(`/component/${x.info.id}/`)}>{x.info.title}</a>
						<span class="muted">{x.info.type} · {x.cols.map((c) => c.title).join(', ')}</span>
					</li>
				{/each}
			</ul>
		</section>
	{/if}

	{#if acks.length}
		<section>
			<h2>Acknowledged</h2>
			<ul class="lines" data-testid="acknowledged">
				{#each acks as { a, s, col }, j (j)}
					<li>
						{#if a.version !== null && col}<a href={hrefAt(col, a.version)}>
								{s.index.versions[a.version].label}
							</a>{:else if a.version !== null}{s.index.versions[a.version].label}{:else}<span
								class="muted"
							>
								not measured yet
							</span>{/if}
						<span>{col?.title ?? a.subject}: {a.reason ?? 'no reason given'}</span>
						<span>(<AckLink ack={a} src={s} />)</span>
					</li>
				{/each}
			</ul>
		</section>
	{/if}
{/if}

<style>
	h1 + .mono {
		margin-top: -8px;
	}
	.ladder {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px;
		margin: 0 0 8px;
		padding: 0;
		list-style: none;
	}
	.lt {
		margin: 0 6px 0 2px;
		color: var(--text-muted);
	}
	.level {
		display: inline-block;
		padding: 2px 10px;
		border: 1px solid var(--border);
		border-radius: 12px;
		font-size: 13px;
		color: var(--text-secondary);
	}
	.by {
		font-size: 11px;
		color: var(--text-muted);
	}
	.lowered {
		color: var(--serious);
	}
	.level.req {
		color: var(--text-primary);
		border-color: var(--good);
		font-weight: 600;
	}
	.claims tbody th {
		white-space: nowrap;
	}
	.below {
		color: var(--serious);
	}
	.timeline {
		max-height: 320px;
		overflow: auto;
		margin-top: 12px;
	}
</style>
