<script lang="ts">
	// Holds a table wider than the page whose first column is a `.pin`. Its scrollbars are along what scrolls only: a
	// browser's own would be under the pinned column too, and beside the header, which don't.
	import type { Snippet } from 'svelte';

	let {
		children,
		height,
		top = $bindable(0)
	}: {
		children: Snippet;
		/** The most it takes: a taller table scrolls down too. */
		height?: number;
		/** How far down it is scrolled. */
		top?: number;
	} = $props();
	let box: HTMLElement;
	let left = $state(0);

	interface Bar {
		length: number;
		thumb: number;
		/** How far the table scrolls per pixel the thumb moves. */
		rate: number;
	}
	let x = $state.raw<Bar | null>(null);
	let y = $state.raw<Bar | null>(null);
	/** One way's scrollbar, from the sizes of what stays in sight, of the box and of the whole table. */
	function barOf(pinned: number, shown: number, all: number): Bar | null {
		if (all - shown <= 1) return null; // only rounded differently
		const length = shown - pinned;
		const thumb = Math.max(24, length ** 2 / (all - pinned));
		return { length, thumb, rate: (all - shown) / Math.max(1, length - thumb) };
	}

	$effect(() => {
		const corner = box.querySelector<HTMLElement>('thead .pin')!;
		const sizes = new ResizeObserver(() => {
			x = barOf(corner.offsetWidth, box.clientWidth, box.scrollWidth);
			y = barOf(corner.offsetHeight, box.clientHeight, box.scrollHeight);
		});
		for (const el of [box, box.querySelector('table')!, corner]) sizes.observe(el);
		return () => sizes.disconnect();
	});

	type Way = 'x' | 'y';
	type Press = PointerEvent & { currentTarget: HTMLElement };
	/** Where on the thumb the pointer holds it: its middle, when pressed beside it. */
	let held = 0;
	function along(e: Press, way: Way) {
		const bar = e.currentTarget.getBoundingClientRect();
		return way === 'x' ? e.clientX - bar.left : e.clientY - bar.top;
	}
	function press(e: Press, way: Way, { thumb, rate }: Bar) {
		if (e.button !== 0) return;
		e.preventDefault(); // it would select text
		e.currentTarget.setPointerCapture(e.pointerId);
		held = along(e, way) - (way === 'x' ? left : top) / rate;
		if (held < 0 || held > thumb) held = thumb / 2;
		drag(e, way, rate);
	}
	function drag(e: Press, way: Way, rate: number) {
		if (e.currentTarget.hasPointerCapture(e.pointerId))
			box[way === 'x' ? 'scrollLeft' : 'scrollTop'] = (along(e, way) - held) * rate;
	}
</script>

<!-- As a browser's own is, for the pointer only: the keys scroll the box. -->
{#snippet scrollbar(way: Way, bar: Bar, at: number)}
	<div
		class="bar {way}"
		data-testid="scrollbar-{way}"
		aria-hidden="true"
		style:--length="{bar.length}px"
		style:--thumb="{bar.thumb}px"
		style:--at="{at / bar.rate}px"
		onpointerdown={(e) => press(e, way, bar)}
		onpointermove={(e) => drag(e, way, bar.rate)}
	>
		<div class="thumb"></div>
	</div>
{/snippet}

<div class="frame">
	<div
		class="scroll"
		style:max-height={height && `${height}px`}
		bind:this={box}
		onscroll={() => {
			left = box.scrollLeft;
			top = box.scrollTop;
		}}
	>
		{@render children()}
	</div>
	{#if x}{@render scrollbar('x', x, left)}{/if}
	{#if y}{@render scrollbar('y', y, top)}{/if}
</div>

<style>
	/* The box, and a strip for each scrollbar it has, at the end of what doesn't scroll. */
	.frame {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		overflow: clip;
		border: 1px solid var(--border);
		border-radius: 6px;
		background: var(--surface-1);
	}
	.scroll {
		border: 0;
		border-radius: 0;
		scrollbar-width: none;
	}
	.bar {
		touch-action: none;
	}
	.x {
		grid-area: 2 / 1;
		justify-self: end;
		width: var(--length);
		padding: 3px 0;
	}
	.y {
		grid-area: 1 / 2;
		align-self: end;
		height: var(--length);
		padding: 0 3px;
	}
	.thumb {
		border-radius: 3px;
		background: var(--text-muted);
	}
	.x .thumb {
		width: var(--thumb);
		height: 6px;
		translate: var(--at);
	}
	.y .thumb {
		width: 6px;
		height: var(--thumb);
		translate: 0 var(--at);
	}
	.bar:is(:hover, :active) .thumb {
		background: var(--text-secondary);
	}
</style>
