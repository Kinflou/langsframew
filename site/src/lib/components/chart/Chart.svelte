<script lang="ts" module>
	export interface SeriesSpec {
		label: string;
		/** A CSS custom property name, e.g. `--series-1`. */
		color: string;
	}
	export interface XMark {
		x: number;
		label: string;
	}
	/** A highlighted point: series `s` (index into `series`) at `x`. */
	export interface Dot {
		x: number;
		s: number;
		/** A CSS custom property name for the ring. */
		color: string;
		/** Filled (true) or a hollow ring. */
		fill: boolean;
	}
	let firstDraw = false;
</script>

<script lang="ts">
	// A uPlot chart. The instance is created once and reused: new data goes in
	// with setData, a changed series set with delSeries/addSeries.
	import uPlot from 'uplot';
	import 'uplot/dist/uPlot.min.css';
	import { onMount, untrack } from 'svelte';
	import { mark } from '#lib/data.svelte.ts';

	let {
		xs,
		ys,
		series,
		xLabel = (x: number) => String(x),
		marks = [],
		pins = [],
		dots = [],
		spreads = [],
		xRange = null,
		logX = false,
		logY = false,
		height = 320,
		yLabel = '',
		fmtY,
		fmtV,
		spanGaps = false,
		onpick,
		onrange,
		onrendered
	}: {
		xs: number[];
		ys: (number | null | undefined)[][];
		series: SeriesSpec[];
		xLabel?: (x: number) => string;
		marks?: XMark[];
		/** Chosen versions: a solid ink line labelled at the foot, and every series' point there emphasised. */
		pins?: XMark[];
		dots?: Dot[];
		/** Per series, each value's relative spread: drawn as a band of value × (1 ± spread / 2). */
		spreads?: ((number | null | undefined)[] | null)[];
		xRange?: [number, number] | null;
		logX?: boolean;
		logY?: boolean;
		height?: number;
		yLabel?: string;
		/** Y tick format (default: compact number). */
		fmtY?: (v: number) => string;
		/** Legend value format (default: full number). */
		fmtV?: (v: number) => string;
		/** Join points across nulls (series that are sparse by nature, like one CI workflow among many). */
		spanGaps?: boolean;
		onpick?: (x: number) => void;
		onrange?: (lo: number, hi: number) => void;
		/** Called once, after the first draw with data: when to fetch what can wait. */
		onrendered?: () => void;
	} = $props();

	let el: HTMLDivElement;
	let u: uPlot | null = null;
	let sig = '';
	let applying = false;
	let theme = $state(0);
	/** Whether this chart has drawn data; `firstDraw` is the page's first, for the budget test. */
	let drawn = false;

	const compact = new Intl.NumberFormat('en-US', { notation: 'compact', maximumFractionDigits: 2 });

	function cssVar(name: string) {
		return getComputedStyle(el).getPropertyValue(name).trim() || '#888';
	}

	function mkSeries(s: SeriesSpec): uPlot.Series {
		const c = cssVar(s.color);
		return {
			label: s.label,
			stroke: c,
			width: 2,
			spanGaps,
			points: { size: 7, stroke: c, fill: cssVar('--surface-1'), width: 2 },
			value: (_u, v) => (v == null ? '–' : fmtV ? fmtV(v) : v.toLocaleString('en-US'))
		};
	}

	function drawMarks(u: uPlot) {
		if (!marks.length) return;
		const ctx = u.ctx;
		const { top, height: h, left, width } = u.bbox;
		ctx.save();
		ctx.strokeStyle = cssVar('--text-muted');
		ctx.fillStyle = cssVar('--text-secondary');
		ctx.lineWidth = devicePixelRatio;
		ctx.setLineDash([4 * devicePixelRatio, 4 * devicePixelRatio]);
		ctx.font = `${11 * devicePixelRatio}px system-ui, sans-serif`;
		ctx.textBaseline = 'top';
		ctx.textAlign = 'left';
		let lastTextEnd = -Infinity;
		for (const m of marks) {
			const x = Math.round(u.valToPos(m.x, 'x', true));
			if (x < left || x > left + width) continue;
			ctx.beginPath();
			ctx.moveTo(x, top);
			ctx.lineTo(x, top + h);
			ctx.stroke();
			const w = ctx.measureText(m.label).width;
			if (x + 3 > lastTextEnd) {
				ctx.fillText(m.label, x + 3 * devicePixelRatio, top + 2 * devicePixelRatio);
				lastTextEnd = x + 3 + w + 6 * devicePixelRatio;
			}
		}
		ctx.restore();
	}

	function drawBands(u: uPlot) {
		if (!spreads.some((s) => s)) return;
		const ctx = u.ctx;
		ctx.save();
		ctx.beginPath();
		ctx.rect(u.bbox.left, u.bbox.top, u.bbox.width, u.bbox.height);
		ctx.clip();
		ctx.globalAlpha = 0.2;
		spreads.forEach((sp, k) => {
			const ys = u.data[k + 1];
			if (!sp || !ys || !u.series[k + 1]?.show) return;
			ctx.fillStyle = cssVar(series[k].color);
			// One polygon per run of points that have both a value and a spread.
			let run: number[] = [];
			const flush = () => {
				if (run.length) {
					ctx.beginPath();
					for (const i of run)
						ctx.lineTo(
							u.valToPos(i, 'x', true),
							u.valToPos((ys[i] as number) * (1 + sp[i]! / 2), 'y', true)
						);
					for (const i of run.reverse())
						ctx.lineTo(
							u.valToPos(i, 'x', true),
							u.valToPos((ys[i] as number) * (1 - sp[i]! / 2), 'y', true)
						);
					ctx.closePath();
					ctx.fill();
				}
				run = [];
			};
			for (let i = 0; i < ys.length; i++) {
				if (ys[i] != null && sp[i] != null) run.push(i);
				else flush();
			}
			flush();
		});
		ctx.restore();
	}

	// Pins use the ink colours (never a series or status hue): a solid line in
	// --text-secondary, the label in an ink pill at the plot's foot (release
	// marks are dashed and labelled at the top), and each series' point at a
	// pin enlarged, filled with its colour and ringed in ink.
	function drawPins(u: uPlot) {
		if (!pins.length) return;
		const ctx = u.ctx;
		const dpr = devicePixelRatio;
		const { top, height: h, left, width } = u.bbox;
		const ink = cssVar('--text-primary');
		const surface = cssVar('--surface-1');
		ctx.save();
		ctx.font = `600 ${11 * dpr}px system-ui, sans-serif`;
		ctx.textBaseline = 'middle';
		ctx.textAlign = 'left';
		const ph = 16 * dpr;
		let lastEnd = Infinity;
		// Right to left, so the newest label wins when two would overlap.
		const xs = pins
			.map((p) => ({ p, x: Math.round(u.valToPos(p.x, 'x', true)) }))
			.filter(({ x }) => x >= left && x <= left + width);
		xs.sort((a, b) => b.x - a.x);
		for (const { x } of xs) {
			ctx.strokeStyle = cssVar('--text-secondary');
			ctx.lineWidth = 1.5 * dpr;
			ctx.beginPath();
			ctx.moveTo(x, top);
			ctx.lineTo(x, top + h);
			ctx.stroke();
		}
		for (const { p, x } of xs) {
			const w = ctx.measureText(p.label).width + 10 * dpr;
			// Centred on the line, kept inside the plot.
			const x0 = Math.min(Math.max(x - w / 2, left), left + width - w);
			if (x0 + w > lastEnd - 2 * dpr) continue;
			lastEnd = x0;
			const y0 = top + h - ph - 2 * dpr;
			ctx.fillStyle = ink;
			ctx.beginPath();
			ctx.roundRect(x0, y0, w, ph, 4 * dpr);
			ctx.fill();
			ctx.fillStyle = surface;
			ctx.fillText(p.label, x0 + 5 * dpr, y0 + ph / 2);
		}
		ctx.lineWidth = 2 * dpr;
		// Larger than a step dot (r 6), so a step drawn on top still shows the ink ring.
		const r = 7 * dpr;
		for (const { p, x } of xs)
			for (let k = 1; k < u.series.length; k++) {
				const v = u.data[k]?.[p.x];
				if (v == null || !u.series[k].show) continue;
				const y = u.valToPos(v, 'y', true);
				ctx.beginPath();
				ctx.arc(x, y, r, 0, 2 * Math.PI);
				ctx.fillStyle = cssVar(series[k - 1].color);
				ctx.fill();
				ctx.strokeStyle = ink;
				ctx.stroke();
			}
		ctx.restore();
	}

	function drawDots(u: uPlot) {
		if (!dots.length) return;
		const ctx = u.ctx;
		const r = 6 * devicePixelRatio;
		ctx.save();
		ctx.lineWidth = 2 * devicePixelRatio;
		for (const d of dots) {
			const v = u.data[d.s + 1]?.[d.x];
			if (v == null || !u.series[d.s + 1]?.show) continue;
			const x = u.valToPos(d.x, 'x', true);
			const y = u.valToPos(v, 'y', true);
			if (x < u.bbox.left || x > u.bbox.left + u.bbox.width) continue;
			const c = cssVar(d.color);
			ctx.beginPath();
			ctx.arc(x, y, r, 0, 2 * Math.PI);
			ctx.fillStyle = d.fill ? c : cssVar('--surface-1');
			ctx.fill();
			ctx.strokeStyle = d.fill ? cssVar('--surface-1') : c;
			ctx.stroke();
		}
		ctx.restore();
	}

	function opts(): uPlot.Options {
		const ink = cssVar('--text-muted');
		const grid = cssVar('--grid');
		const axis: uPlot.Axis = {
			stroke: ink,
			grid: { stroke: grid, width: 1 },
			ticks: { stroke: grid, width: 1 },
			font: '12px system-ui, sans-serif'
		};
		return {
			width: el.clientWidth || 600,
			height,
			scales: {
				x: logX ? { time: false, distr: 3, log: 2 } : { time: false },
				...(logY ? { y: { distr: 3, log: 10 } } : {})
			},
			axes: [
				{
					...axis,
					space: logX ? 40 : 110,
					incrs: logX ? undefined : [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000],
					values: (_u, splits) => splits.map((x) => (x == null ? '' : xLabel(x)))
				},
				{
					...axis,
					size: 64,
					label: yLabel || undefined,
					values: (_u, splits) => splits.map((v) => (v == null ? '' : fmtY ? fmtY(v) : compact.format(v)))
				}
			],
			legend: { live: true },
			cursor: { drag: { x: !logX, y: false }, points: { size: 9 } },
			series: [{ label: logX ? 'size' : 'version', value: (_u, v) => (v == null ? '–' : xLabel(v)) }],
			hooks: {
				drawAxes: [drawBands],
				draw: [
					(u) => {
						drawMarks(u);
						drawPins(u);
						drawDots(u);
						if (drawn || !u.data[0]?.length) return;
						drawn = true;
						if (!firstDraw) {
							firstDraw = true;
							mark('chart-rendered');
							(window as unknown as { __chartRendered: number }).__chartRendered = performance.now();
						}
						onrendered?.();
					}
				],
				setScale: [
					(u, key) => {
						if (key !== 'x' || applying || !onrange) return;
						const { min, max } = u.scales.x;
						if (min != null && max != null) onrange(Math.round(min), Math.round(max));
					}
				]
			}
		};
	}

	function create() {
		u?.destroy();
		sig = '';
		u = new uPlot(opts(), [[]], el);
		let down: [number, number] | null = null;
		u.over.addEventListener('mousedown', (e) => (down = [e.clientX, e.clientY]));
		u.over.addEventListener('click', (e) => {
			if (!u || !onpick) return;
			if (down && Math.hypot(e.clientX - down[0], e.clientY - down[1]) > 4) return;
			const i = u.cursor.idx;
			if (i != null) onpick(u.data[0][i]);
		});
		u.over.style.cursor = onpick ? 'pointer' : '';
	}

	function apply() {
		if (!u) return;
		const s = series.map((x) => x.label + '\u0000' + x.color).join('\u0001');
		if (s !== sig) {
			for (let i = u.series.length - 1; i >= 1; i--) u.delSeries(i);
			for (const x of series) u.addSeries(mkSeries(x));
			sig = s;
		}
		applying = true;
		u.setData([xs, ...ys] as uPlot.AlignedData, true);
		if (xRange && xs.length) u.setScale('x', { min: xRange[0], max: xRange[1] });
		applying = false;
	}

	onMount(() => {
		create();
		const ro = new ResizeObserver(() => u?.setSize({ width: el.clientWidth, height }));
		ro.observe(el);
		// The header's toggle switches data-theme on <html>; redraw in its colours.
		const mo = new MutationObserver(() => theme++);
		mo.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
		return () => {
			ro.disconnect();
			mo.disconnect();
			u?.destroy();
			u = null;
		};
	});

	$effect(() => {
		// Recreate only when the colours change; everything else is setData.
		if (theme > 0) {
			create();
			untrack(apply);
		}
	});

	$effect(() => {
		void [xs, ys, series, xRange, marks, pins, dots, spreads];
		apply();
	});
</script>

<div class="chart" bind:this={el}></div>

<style>
	.chart {
		width: 100%;
		min-height: 120px;
	}
	.chart :global(.u-legend) {
		font-size: 12px;
		color: var(--text-secondary);
		text-align: left;
	}
	.chart :global(.u-legend .u-marker) {
		border-radius: 2px;
	}
	.chart :global(.u-select) {
		background: color-mix(in srgb, var(--series-1) 15%, transparent);
	}
</style>
