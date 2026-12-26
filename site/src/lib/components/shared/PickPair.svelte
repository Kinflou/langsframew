<script lang="ts">
	// The versions A and B of a comparison, `?a=` and `?b=`.
	import type { PickItem } from '#lib/pick.ts';
	import type { UrlState } from '#lib/url.svelte.ts';
	import VersionPicker from './VersionPicker.svelte';

	let { items, url }: { items: PickItem[]; url: UrlState } = $props();
</script>

<div class="row">
	<span>A</span>
	<VersionPicker name="a" {items} value={url.get('a')} onpick={(k) => url.set({ a: k })} />
	<span>B</span>
	<VersionPicker name="b" {items} value={url.get('b')} onpick={(k) => url.set({ b: k })} />
</div>
