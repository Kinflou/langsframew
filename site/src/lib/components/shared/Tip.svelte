<script lang="ts">
	// Shows the `data-tip` of what is pointed at or focused inside it: its first line large, the others below.
	import type { Snippet } from 'svelte';

	let { children }: { children: Snippet } = $props();
	let lines = $state<string[]>([]);
	/** Whether it is for what has the focus, not for what is pointed at. */
	let focused = false;
	// Where it is asked for, its size and the window's.
	let x = $state(0);
	let y = $state(0);
	let width = $state(0);
	let height = $state(0);
	let innerWidth = $state(0);
	let innerHeight = $state(0);

	// Right of the pointer and below it, kept in the window; above it where there's no room below.
	let left = $derived(Math.max(8, Math.min(x + 14, innerWidth - width - 8)));
	let top = $derived(y + 18 + height > innerHeight ? Math.max(8, y - height - 12) : y + 18);

	function show(target: EventTarget | null, at: { x: number; y: number }, byFocus = false) {
		const tip = target instanceof Element ? target.closest('[data-tip]')?.getAttribute('data-tip') : null;
		lines = tip ? tip.split('\n') : [];
		focused = byFocus;
		x = at.x;
		y = at.y;
	}
	const hide = () => (lines = []);
	function focus(e: FocusEvent) {
		const at = e.target as Element;
		if (!at.matches(':focus-visible')) return; // a click's: the pointer is there
		const box = at.getBoundingClientRect();
		show(at, { x: box.left, y: box.bottom - 12 }, true);
	}
</script>

<svelte:window
	bind:innerWidth
	bind:innerHeight
	onscrollcapture={hide}
	onkeydown={(e) => e.key === 'Escape' && hide()}
/>

<div
	role="none"
	onpointermove={(e) => e.pointerType !== 'touch' && show(e.target, e)}
	onpointerleave={hide}
	onfocusin={focus}
	onfocusout={() => focused && hide()}
>
	{@render children()}
</div>
{#if lines.length}
	<div
		class="tip"
		role="tooltip"
		bind:offsetWidth={width}
		bind:offsetHeight={height}
		style:left="{left}px"
		style:top="{top}px"
	>
		{#each lines as line, i (i)}<div>{line}</div>{/each}
	</div>
{/if}

<style>
	.tip {
		position: fixed;
		z-index: 30;
		/* Its own width, however near the window's edge it is. */
		width: max-content;
		max-width: min(340px, calc(100vw - 16px));
		padding: 8px 10px;
		font-size: 13px;
		color: var(--text-secondary);
		background: var(--surface-1);
		border: 1px solid var(--text-muted);
		border-radius: 8px;
		box-shadow: 0 6px 20px rgb(0 0 0 / 0.3);
		overflow-wrap: anywhere;
		pointer-events: none;
	}
	.tip div:first-child {
		font-size: 15px;
		font-weight: 600;
		color: var(--text-primary);
	}
</style>
