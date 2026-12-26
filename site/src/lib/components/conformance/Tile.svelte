<script lang="ts" module>
	const GLYPHS: Record<string, string> = {
		proven: '✓',
		unproven: '○',
		regressed: '↓',
		partial: '◐',
		ignored: '–',
		unsupported: '✕',
		'n/a': '·'
	};
</script>

<script lang="ts">
	// A verdict as a matrix's cell shows it: its colour (the global .s-* classes) and a glyph, so none is told by colour
	// alone, and its claim's flags.
	import type { Value } from '#lib/dataset.ts';
	import Flags from './Flags.svelte';

	let { v, flags = [], small = false }: { v: Value | undefined; flags?: string[]; small?: boolean } = $props();
</script>

<span class={['tile', `s-${v ?? 'none'}`, { small }]}>{GLYPHS[String(v)] ?? ''}<Flags {flags} /></span>

<style>
	.tile {
		position: relative;
		display: inline-grid;
		place-items: center;
		box-sizing: border-box;
		width: 22px;
		height: 22px;
		padding: 0;
		border-radius: 4px;
		font-size: 12px;
		font-weight: 700;
		line-height: 1;
		color: var(--surface-1);
	}
	.tile :global(.flag) {
		position: absolute;
		top: -5px;
		right: -5px;
		box-shadow: 0 0 0 1px var(--surface-1);
	}
	.tile :global(.flag + .flag) {
		right: 8px;
	}
	.small {
		width: 16px;
		height: 16px;
		font-size: 10px;
	}
	.s-unproven {
		color: var(--good);
	}
	.s-partial {
		color: #0b0b0b;
	}
	.s-ignored {
		color: var(--text-secondary);
	}
</style>
