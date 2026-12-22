<script lang="ts">
	// /conformance/<matrix>/<feature>/: one feature of a matrix across every column on
	// it. What proves it, each column's claim at its newest version with the tests behind
	// it, the fuzz targets and benchmarks it names (DATA.md "Evidence"), how the verdicts
	// moved, the components that claim it and the acknowledged drops. An id that is only
	// the first part of features' ids gets their group's page (FeatureGroup).
	import { onMount, untrack } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import Code from './Code.svelte';
	import Tests from './Tests.svelte';
	import Flags from './Flags.svelte';
	import FeatureGroup, { membersOf } from './FeatureGroup.svelte';
	import VerdictStrip from './VerdictStrip.svelte';
	import { featureHref, fmtNum, loadManifest, loadMembers, loadSource, parseSubject, shortCommit, shortDate, under, whyText, type AckEntry, type Claim, type ComponentInfo, type ConfShard, type Feature, type Location, type ManifestSource, type Source, type Value } from './data.svelte';

	interface Column {
		s: Source;
		subject: string;
		/** The subject's name (with its source's title where names could clash) and its axes, and both as one line */
		name: string;
		axes: [string, string][];
		title: string;
		/** The metric index of its `verdict` (its `state` in a dataset without verdicts) and `level` rows */
		verdict: number;
		level: number | undefined;
	}

	let { matrix, feature }: { matrix: string; feature: string } = $props();
	let srcs = $state<Source[]>([]);
	let unpublished = $state<ManifestSource[]>([]);
	let shards = $state<Record<string, ConfShard>>({});
	let components = $state<{ info: ComponentInfo; members: Record<string, string[]> }[]>([]);
	/** The sources the claims' evidence is in, by id. */
	let evSrcs = $state<Record<string, Source>>({});
	let err = $state('');
	let loaded = $state(false);

	onMount(() => {
		const m = untrack(() => matrix);
		loadManifest()
			.then(async (man) => {
				const mine = man.sources.filter((s) => s.kind === 'conformance' && s.matrix === m);
				unpublished = mine.filter((s) => s.status !== 'ok');
				const ok = await Promise.all(
					mine
						.filter((s) => s.status === 'ok')
						.map((s) =>
							loadSource(s.id).then(
								(x) => {
									x.loadAll(); // the history needs every version
									x.shard<ConfShard>(x.latest()).then(
										(sh) => {
										shards[s.id] = sh;
									},
										() => {}
									);
									return x;
								},
								(e) => ((unpublished = [...unpublished, { ...s, reason: String(e.message ?? e) }]), null)
							)
						)
				);
				srcs = ok.filter((x): x is Source => !!x);
				loaded = true;
				const evIds = new Set(srcs.flatMap((s) => [s.index.evidence?.fuzz, s.index.evidence?.bench]).filter((x) => !!x));
				for (const id of evIds)
					loadSource(id!).then(
						async (x) => (await x.loadInitial(), (evSrcs[id!] = x)),
						() => {}
					);
				const ids = new Set(mine.map((s) => s.id));
				for (const c of man.components.filter((c) => c.sources.some((sid) => ids.has(sid))))
					loadMembers(c).then(
						(members) => (components = [...components, { info: c, members }].sort((a, b) => man.components.indexOf(a.info) - man.components.indexOf(b.info))),
						() => {}
					);
			})
			.catch((e) => (err = String(e.message ?? e)));
	});

	// Columns: every subject, of every source on the matrix, with a claim about this feature.
	let columns = $derived.by(() => {
		const out: Column[] = [];
		for (const s of srcs) {
			const by = new Map<string, Partial<Record<string, number>>>();
			s.index.metrics.forEach((m, i) => {
				const cut = m.key.indexOf('/');
				if (m.key.slice(cut + 1) !== feature) return;
				const subject = m.key.slice(0, cut);
				by.set(subject, { ...by.get(subject), [m.metric]: i });
			});
			for (const [subject, rows] of by) {
				const verdict = rows.verdict ?? rows.state;
				if (verdict === undefined) continue;
				const { name, axes } = parseSubject(subject);
				out.push({ s, subject, name, axes, title: '', verdict, level: rows.level });
			}
		}
		// A name two sources share gets its source's title.
		for (const c of out) {
			if (out.some((d) => d.s !== c.s && d.name === c.name)) c.name = `${c.name} (${c.s.index.title})`;
			c.title = [c.name, ...c.axes.map(([, v]) => v)].join(' · ');
		}
		return out;
	});
	let info = $derived.by((): Feature | null => {
		for (const s of srcs) if (s.index.features?.[feature]) return s.index.features[feature];
		return null;
	});
	let title = $derived((info?.title ?? feature).replaceAll('`', ''));
	let group = $derived(feature.includes('/') ? feature.slice(0, feature.indexOf('/')) : null);
	/** Every feature of the matrix's catalogs, by id. */
	let catalog = $derived.by(() => {
		const out: Record<string, Feature> = {};
		for (const s of srcs) for (const [id, f] of Object.entries(s.index.features ?? {})) out[id] ??= f;
		return out;
	});
	/** Its parts (DATA.md "Composition"), in catalog order. */
	let parts = $derived(Object.entries(catalog).filter(([, f]) => f.parent === feature));
	/** The features of the group it names, when it isn't a feature itself. */
	let members = $derived(info || columns.length ? [] : membersOf(catalog, feature));
	const titleOf = (id: string) => (catalog[id]?.title ?? id).replaceAll('`', '');

	function value(c: Column, i: number | undefined, vi: number): Value | undefined {
		if (i === undefined) return undefined;
		void c.s.rev;
		return c.s.columns[i][vi];
	}
	/** The column's verdict at its newest version, and the version it has held it since. */
	function current(c: Column) {
		const vi = c.s.latest();
		const v = value(c, c.verdict, vi);
		let since = vi;
		while (since > 0 && value(c, c.verdict, since - 1) === v) since--;
		// `since` is only known once the versions before it are loaded.
		return { v, since: since > 0 && value(c, c.verdict, since - 1) === undefined ? null : since };
	}
	function matrixHref(c: Column, vi?: number) {
		const q = new URLSearchParams();
		if (vi !== undefined) q.set('at', `${c.s.index.id}:${c.s.index.versions[vi].label}`);
		q.set('cell', `${c.s.index.id}.${c.subject}/${feature}`);
		return `${under(`/conformance/${matrix}/`)}?${q}`;
	}
	const claimOf = (c: Column): Claim | undefined => shards[c.s.index.id]?.subjects?.[c.subject]?.[feature];
	/** The column's role, when this feature is outside it. */
	const outsideRole = (c: Column) => {
		const role = c.s.index.roles?.[shards[c.s.index.id]?.roles?.[c.subject] ?? ''];
		return role && !info?.retired && !role.features.includes(feature) ? role : null;
	};
	const partsOf = (c: Column) => shards[c.s.index.id]?.parts?.[c.subject]?.[feature];
	const isUrl = (s: string) => /^https?:\/\//.test(s);

	// Each column's named evidence: fuzz targets at the version its checks read, and
	// benchmarks at their newest value.
	interface EvRow {
		c: Column;
		kind: 'fuzz' | 'bench';
		key: string;
		src: Source | undefined;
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
			const fsrc = ev?.fuzz ? evSrcs[ev.fuzz] : undefined;
			const fid = shards[c.s.index.id]?.evidence?.fuzz;
			const fvi = fsrc && fid ? fsrc.index.versions.findIndex((v) => v.id === fid) : -1;
			// The check read these keys when the reported level reached a checked one.
			const levels = info?.levels ?? [];
			const at = levels.indexOf(claim.reported_level ?? '');
			const checked = at >= 0 && levels.slice(0, at + 1).some((l) => info?.checks?.[l]?.by === 'fuzz');
			for (const key of claim.fuzzed_by ?? []) {
				// Its own reason, else one about the whole check (`stale`, `no version`).
				const why = claim.lowered?.why.find((w) => w.key === key) ?? claim.lowered?.why.find((w) => w.key === null);
				out.push({ c, kind: 'fuzz', key, src: fsrc, vi: fvi >= 0 ? fvi : null, reason: why ? why.reason : checked ? null : undefined });
			}
			const bsrc = ev?.bench ? evSrcs[ev.bench] : undefined;
			for (const key of claim.benched_by ?? []) out.push({ c, kind: 'bench', key, src: bsrc, vi: null, reason: undefined });
		}
		return out;
	});
	// Each evidence source's locations, at the version its row shows: `<source id>:<version>`.
	let evLocs = $state<Record<string, Record<string, Location>>>({});
	const evAt = (r: EvRow) => `${r.src?.index.id}:${r.vi ?? r.src?.latest()}`;
	$effect(() => {
		for (const r of evidence) {
			if (!r.src) continue;
			if (r.vi !== null) r.src.loadVersion(r.vi);
			const at = evAt(r);
			if (!(at in evLocs))
				r.src.shard<{ locations?: Record<string, Location> }>(r.vi ?? r.src.latest()).then(
					(sh) => {
						evLocs[at] = sh.locations ?? {};
					},
					() => {}
				);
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
		const shown = r.kind === 'fuzz' ? ms.filter((x) => ['verdict', 'executions', 'findings'].includes(x.m.metric)) : ms;
		// A benchmark with one metric needs no name for it.
		return shown.map((x) => (r.kind === 'bench' && ms.length === 1 ? '' : `${x.m.metric} `) + fmtNum(val(x.i))).join(' · ');
	}
	function evHref(r: EvRow) {
		if (!r.src) return null;
		const base = under(`/${r.kind}/${r.src.index.id}/`);
		if (r.kind === 'fuzz') return base;
		const series = r.src.multiMetric ? r.src.index.metrics.filter((m) => m.key === r.key).map((m) => `${r.key}~${m.metric}`) : [r.key];
		return `${base}?s=${series.map(encodeURIComponent).join(',')}`;
	}

	let strip = $derived(
		columns.map((c) => ({
			name: c.title,
			cells: c.s.index.versions.map((v, vi) => ({ v: value(c, c.verdict, vi), label: v.label, vi }))
		}))
	);
	function pick(vi: number, name: string) {
		const c = columns.find((x) => x.title === name);
		if (c) goto(matrixHref(c, vi));
	}

	// Every column's verdict changes, newest first, from when it was first listed.
	let changes = $derived.by(() => {
		const out: { c: Column; vi: number; from: Value | undefined; to: Value | undefined }[] = [];
		for (const c of columns) {
			let prev: Value | undefined = undefined;
			let seen = false;
			c.s.index.versions.forEach((_, vi) => {
				const v = value(c, c.verdict, vi);
				if (v === undefined || (!seen && v === null)) return;
				if (!seen || v !== prev) out.push({ c, vi, from: seen ? prev : undefined, to: v });
				prev = v;
				seen = true;
			});
		}
		const date = (x: (typeof out)[number]) => x.c.s.index.versions[x.vi].date;
		return out.sort((a, b) => (date(a) < date(b) ? 1 : date(a) > date(b) ? -1 : 0));
	});

	let claimedBy = $derived(
		components
			.map(({ info, members }) => ({ info, cols: columns.filter((c) => members[c.s.index.id]?.includes(`${c.subject}/${feature}`)) }))
			.filter((x) => x.cols.length)
	);
	let acks = $derived(
		srcs.flatMap((s) =>
			((s.index.ledger ?? []).filter((e) => e.kind === 'acknowledged' && e.feature === feature) as AckEntry[]).map((a) => ({
				a,
				s,
				col: columns.find((c) => c.s === s && c.subject === a.subject)
			}))
		)
	);
</script>

<svelte:head><title>{title} · {matrix} conformance · {page.data.site.title}</title></svelte:head>

<p class="muted crumbs">
	<a href={under('/conformance/')}>Conformance</a> / <a href={under(`/conformance/${matrix}/`)}>{matrix}</a>{#if info?.parent}{' '}/ <a href={featureHref(matrix, info.parent)}>{titleOf(info.parent)}</a>{:else if group}{' '}/ <a href={featureHref(matrix, group)}>{group}</a>{/if}
</p>
<h1>{title}</h1>
{#if !members.length}<p class="muted mono">{feature}{#if info?.optional}{' '}· optional: an implementation may leave it out{/if}{#if info?.retired}{' '}· retired: no longer in the catalog{/if}</p>{/if}
{#if info?.description}<p class="secondary">{info.description}</p>{/if}
{#if err}<p class="error">{err}</p>{/if}
{#each unpublished as u (u.id)}
	<p class="muted">{u.title}: not published yet ({u.reason})</p>
{/each}

{#if !loaded}
	{#if !err}<p class="muted">loading…</p>{/if}
{:else if members.length}
	<FeatureGroup {matrix} {catalog} {members} {srcs} />
{:else if !columns.length && !info}
	<p class="muted">No feature "{feature}" on the {matrix} matrix.</p>
{:else}
	<section>
		<h2>What proves it</h2>
		{#if info?.levels}
			<ol class="ladder" aria-label="evidence levels, weakest first">
				{#each info.levels as l, i (l)}
					<li>
						{#if i}<span class="lt" aria-hidden="true">&lt;</span>{/if}<span class="level" class:req={l === info.requires}>{l}{#if info.checks?.[l]}<span class="by">{` · checked by ${info.checks[l].by}`}</span>{/if}</span>
					</li>
				{/each}
			</ol>
		{/if}
		<p class="secondary">
			{#if info?.requires}
				A supported claim is proven once its evidence reaches <strong>{info.requires}</strong>; below it, the claim is unproven.
			{:else}
				Any supported claim counts as proven{#if info?.levels}; the level records how far its evidence went{/if}.
			{/if}
			{#each Object.entries(info?.checks ?? {}) as [l, { by, within }] (l)}
				{' '}<strong>{l}</strong> is checked: a claim reaches it only when the {by} targets it names ran clean (and its properties pass) in its {by} source{#if within}, in a run no more than {within} {within === 1 ? 'day' : 'days'} older than the claim{/if}.
			{/each}
		</p>
	</section>

	{#if parts.length}
		<section>
			<h2>Parts</h2>
			<p class="secondary">Its verdict comes from its required parts, where a column doesn't claim it directly: proven when every one is, partial when some are. Optional parts are shown, but don't count.</p>
			<ul class="plain">
				{#each parts as [id, f] (id)}
					<li><a href={featureHref(matrix, id)}>{titleOf(id)}</a><span class="muted mono small">{id}</span>{#if f.optional}<span class="muted small">optional</span>{/if}</li>
				{/each}
			</ul>
		</section>
	{/if}

	<section>
		<h2>Support</h2>
		{#if columns.length}
			<div class="scroll">
				<table class="support">
					<thead>
						<tr><th>column</th><th>verdict</th><th>since</th><th>level</th><th>tests</th><th>note</th></tr>
					</thead>
					<tbody>
						{#each columns as c (`${c.s.index.id}.${c.subject}`)}
							{@const cur = current(c)}
							{@const lv = value(c, c.level, c.s.latest())}
							{@const claim = claimOf(c)}
							{@const acked = acks.some((x) => x.col === c)}
							<tr>
								<th>
									{c.name}{#each c.axes as [k, v] (k)}{' '}<span class="axis" title={k}>{v}</span>{/each}
									<div class="muted small">{c.s.index.title} {c.s.index.versions[c.s.latest()].label}</div>
								</th>
								<td>
									<a class="state" href={matrixHref(c)}><span class="swatch s-{cur.v ?? 'none'}"></span>{cur.v ?? 'not listed'}<Flags flags={Object.keys(claim?.flags ?? {})} /></a>
									{#if acked}<div class="muted small" title="a drop of this claim is acknowledged in the ledger">acknowledged</div>{/if}
									{#if outsideRole(c)}<div class="muted small" title={outsideRole(c)?.description}>outside its role, {outsideRole(c)?.title}</div>{/if}
									{#if partsOf(c)}
										{@const p = partsOf(c)!}
										<div class="muted small" title={p.missing.length ? `not proven: ${p.missing.map(titleOf).join(', ')}` : undefined}>{p.proven.length} of {p.proven.length + p.missing.length} parts proven{claim ? '' : ', no claim of its own'}</div>
									{/if}
								</td>
								<td class="muted">{cur.since === null ? '…' : c.s.index.versions[cur.since].label}</td>
								<td class:below={cur.v === 'unproven'}>
									{lv ?? '–'}
									{#if claim?.lowered}<div class="small lowered" title={whyText(claim.lowered)}>claimed {claim.lowered.from} · {whyText(claim.lowered)}</div>{/if}
								</td>
								<td>
									<Tests {claim} locs={shards[c.s.index.id]?.locations} dash />
								</td>
								<td>
									{claim?.note ?? ''}
									{#if claim?.tracking}
										<div class="small">
											{#if isUrl(claim.tracking)}<a href={claim.tracking}>{claim.tracking}</a>{:else}{claim.tracking}{/if}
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
			<p class="muted">The fuzz targets and benchmarks each column names for it; a fuzz target at the version its checks read. A key opens its file; its values, its chart.</p>
			<div class="scroll">
				<table class="support">
					<thead>
						<tr><th>column</th><th>kind</th><th>key</th><th>values</th><th>check</th></tr>
					</thead>
					<tbody>
						{#each evidence as r (`${r.c.s.index.id}.${r.c.subject}.${r.kind}.${r.key}`)}
							{@const href = evHref(r)}
							<tr>
								<th>{r.c.title}</th>
								<td>{r.kind === 'fuzz' ? 'fuzzed by' : 'benched by'}</td>
								<td><Code text={r.key} loc={evLocs[evAt(r)]?.[r.key]} /></td>
								<td class="mono small">
									{#if href}<a {href}>{evValues(r)}</a>{:else}{r.src ? evValues(r) : `no ${r.kind} source`}{/if}{#if r.src && r.vi !== null}{' '}<span class="muted">at {r.src.index.versions[r.vi].label}</span>{/if}
								</td>
								<td>
									{#if r.reason === undefined}<span class="muted">–</span>
									{:else if r.reason === null}<span class="state"><span class="swatch s-pass"></span>ok</span>
									{:else}<span class="state lowered"><span class="swatch s-fail"></span>{r.reason}</span>{/if}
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
			<ol class="timeline">
				{#each changes as t (`${t.c.s.index.id}.${t.c.subject}.${t.vi}`)}
					{@const v = t.c.s.index.versions[t.vi]}
					<li>
						<span class="muted">{shortDate(v.date)}</span>
						<a href={matrixHref(t.c, t.vi)}>{v.label}</a>
						<span>{t.c.title}</span>
						{#if t.from !== undefined}<span class="state"><span class="swatch s-{t.from ?? 'none'}"></span>{t.from ?? 'not listed'}</span> →{/if}
						<span class="state"><span class="swatch s-{t.to ?? 'none'}"></span>{t.to ?? 'not listed'}</span>
					</li>
				{/each}
			</ol>
		</section>
	{/if}

	{#if claimedBy.length}
		<section>
			<h2>Components</h2>
			<ul class="plain">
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
			<ul class="plain" data-testid="acknowledged">
				{#each acks as { a, s, col }, j (j)}
					<li>
						{#if a.version !== null && col}<a href={matrixHref(col, a.version)}>{s.index.versions[a.version].label}</a>{:else if a.version !== null}{s.index.versions[a.version].label}{:else}<span class="muted">not measured yet</span>{/if}
						<span>{col?.title ?? a.subject}: {a.reason ?? 'no reason given'}</span>
						<span>(<a href={a.pr !== null ? `${s.index.repo_url}/pull/${a.pr}` : `${s.index.repo_url}/commit/${a.commit}`}>{a.pr !== null ? `#${a.pr}` : shortCommit(a.commit!)}</a>)</span>
					</li>
				{/each}
			</ul>
		</section>
	{/if}
{/if}

<style>
	.crumbs {
		margin: 0 0 4px;
		font-size: 13px;
	}
	h1 + .mono {
		margin-top: -8px;
	}
	.small {
		font-size: 12px;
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
	.scroll {
		overflow-x: auto;
		border: 1px solid var(--border);
		border-radius: 6px;
		background: var(--surface-1);
	}
	.support {
		width: 100%;
		border-collapse: collapse;
	}
	.support th,
	.support td {
		text-align: left;
		vertical-align: top;
		padding: 4px 8px;
		border-bottom: 1px solid var(--grid);
		font-weight: normal;
	}
	.support thead th {
		background: var(--surface-2);
		font-weight: 600;
		white-space: nowrap;
	}
	.support tbody th {
		white-space: nowrap;
	}
	.support a.state {
		color: inherit;
		text-decoration: none;
	}
	.support a.state:hover {
		text-decoration: underline;
	}
	.below {
		color: var(--serious);
	}
	.timeline,
	.plain {
		padding: 0;
		list-style: none;
	}
	.timeline li,
	.plain li {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 10px;
		align-items: baseline;
		padding: 3px 0;
		border-bottom: 1px solid var(--grid);
	}
	.timeline {
		max-height: 320px;
		overflow: auto;
		margin-top: 12px;
	}
</style>
