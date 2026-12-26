<script lang="ts" module>
	/** Verdicts (and states, for a dataset without verdicts) in stacking order, with their fill. */
	export const VERDICT_FILL: Record<string, string> = {
		proven: 'var(--good)',
		supported: 'var(--good)',
		unproven: 'var(--text-muted)',
		regressed: 'var(--critical)',
		partial: 'var(--warning)',
		ignored: 'var(--neutral)',
		unsupported: 'var(--critical)'
	};
</script>

<script lang="ts">
	import { provenOf, totalOf } from '#lib/conformance.ts';

	// One column's verdict counts over its versions, stacked; a click picks the nearest version.
	let {
		title,
		axes = [],
		versions,
		counts,
		max,
		at,
		onpick
	}: {
		title: string;
		/** Shown after the title as tags, key on hover */
		axes?: [string, string][];
		versions: { label: string }[];
		/** Per version, how many features are at each verdict; null where the version isn't loaded. */
		counts: (Map<string, number> | null)[];
		/** The y scale's top, shared by every chart on the page. */
		max: number;
		at: number | null;
		onpick: (vi: number) => void;
	} = $props();

	// Drawn at the card's width in pixels, so a wide card doesn't scale up its height or text.
	let W = $state(240);
	const H = 110,
		PL = 24,
		PR = 6,
		PT = 6,
		PB = 16;
	let n = $derived(versions.length);
	let pts = $derived(counts.flatMap((c, vi) => (c ? [{ vi, c }] : [])));
	// The x axis starts at the first loaded version, not at versions nobody has fetched yet.
	let lo = $derived(pts[0]?.vi ?? 0);
	const x = (vi: number) => PL + (n - 1 > lo ? ((W - PL - PR) * (vi - lo)) / (n - 1 - lo) : 0);
	const y = (c: number) => PT + (H - PT - PB) * (1 - c / Math.max(1, max));
	let layers = $derived.by(() => {
		const base = pts.map(() => 0);
		const out: { k: string; fill: string; points: string }[] = [];
		for (const [k, fill] of Object.entries(VERDICT_FILL)) {
			const top = pts.map((p, j) => base[j] + (p.c.get(k) ?? 0));
			if (top.some((t, j) => t !== base[j])) {
				const upper = pts.map((p, j) => `${x(p.vi)},${y(top[j])}`);
				const lower = pts.map((p, j) => `${x(p.vi)},${y(base[j])}`).reverse();
				out.push({ k, fill, points: [...upper, ...lower].join(' ') });
			}
			top.forEach((t, j) => (base[j] = t));
		}
		return out;
	});

	let hover = $state<number | null>(null);
	function nearest(e: PointerEvent) {
		const r = (e.currentTarget as SVGElement).getBoundingClientRect();
		const px = ((e.clientX - r.left) / r.width) * W;
		let best: number | null = null;
		for (const p of pts) if (best === null || Math.abs(x(p.vi) - px) < Math.abs(x(best) - px)) best = p.vi;
		return best;
	}
	/** Arrow keys pick the previous or next loaded version. */
	function step(e: KeyboardEvent) {
		const d = e.key === 'ArrowLeft' ? -1 : e.key === 'ArrowRight' ? 1 : 0;
		if (!d || !pts.length) return;
		e.preventDefault();
		const cur = pts.findIndex((p) => p.vi === at);
		const next =
			cur >= 0
				? pts[cur + d]
				: d > 0
					? pts.find((p) => p.vi > (at ?? -1))
					: pts.findLast((p) => p.vi < (at ?? n));
		if (next) onpick(next.vi);
	}
	let shown = $derived(hover ?? at);
	let shownCounts = $derived(shown === null ? null : counts[shown]);
</script>

<figure>
	<figcaption>
		<span>
			{title}{#each axes as [k, v] (k)}{' '}<span class="axis" title="{k}: {v}">{v}</span>{/each}
		</span>
		<span class="muted">
			{#if shown !== null && shownCounts}{provenOf(shownCounts)}/{totalOf(shownCounts)} proven at {versions[shown]
					.label}{/if}
		</span>
	</figcaption>
	<div class="plot" bind:clientWidth={W}>
		<svg
			width={W}
			height={H}
			viewBox="0 0 {W} {H}"
			role="slider"
			tabindex="0"
			aria-label="{title}: verdict counts per version"
			aria-valuemin={0}
			aria-valuemax={n - 1}
			aria-valuenow={at ?? undefined}
			aria-valuetext={at !== null ? versions[at].label : undefined}
			onkeydown={step}
			onpointermove={(e) => (hover = nearest(e))}
			onpointerleave={() => (hover = null)}
			onclick={(e) => {
				const vi = nearest(e as unknown as PointerEvent);
				if (vi !== null) onpick(vi);
			}}
		>
			{#each [0, max / 2, max] as c (c)}
				<line x1={PL} x2={W - PR} y1={y(c)} y2={y(c)} stroke="var(--grid)" />
				<text x={PL - 4} y={y(c) + 3} text-anchor="end">{Math.round(c)}</text>
			{/each}
			{#each layers as l (l.k)}<polygon
					points={l.points}
					fill={l.fill}
					stroke={l.k === 'regressed' ? 'var(--warning)' : 'var(--surface-1)'}
					stroke-width="1"
				/>{/each}
			{#if at !== null}<line class="at" x1={x(at)} x2={x(at)} y1={PT} y2={H - PB} />{/if}
			{#if hover !== null && hover !== at}<line
					class="hover"
					x1={x(hover)}
					x2={x(hover)}
					y1={PT}
					y2={H - PB}
				/>{/if}
			{#if n}
				<text x={x(lo)} y={H - 3}>{versions[lo].label}</text>
				{#if n - 1 > lo}<text x={x(n - 1)} y={H - 3} text-anchor="end">{versions[n - 1].label}</text>{/if}
			{/if}
		</svg>
	</div>
</figure>

<style>
	figure {
		margin: 0;
		padding: 10px 12px;
		border: 1px solid var(--border);
		border-radius: 6px;
		background: var(--surface-1);
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 6px;
		min-width: 0;
	}
	figcaption {
		display: grid;
		gap: 2px;
		font-size: 13px;
		font-weight: 600;
	}
	figcaption .muted {
		font-weight: normal;
		font-variant-numeric: tabular-nums;
	}
	figcaption span {
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
		white-space: nowrap;
	}
	.plot {
		overflow: hidden;
	}
	svg {
		display: block;
		cursor: pointer;
	}
	text {
		font-size: 11px;
		fill: var(--text-muted);
	}
	.at {
		stroke: var(--text-primary);
		stroke-width: 1.5;
	}
	.hover {
		stroke: var(--text-muted);
		stroke-dasharray: 2 2;
	}
</style>
