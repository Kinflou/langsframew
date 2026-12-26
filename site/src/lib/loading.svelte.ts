import { onMount } from 'svelte';
import { errText } from './load.ts';

/** What a component loads when it is mounted: `value` once it has loaded, or `err` when it didn't. */
export class Loading<T> {
	value = $state.raw<T | null>(null);
	err = $state('');

	constructor(load: () => Promise<T>) {
		onMount(() => {
			load().then(
				(x) => (this.value = x),
				(e) => (this.err = errText(e))
			);
		});
	}
}
