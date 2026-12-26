// Marks for the budget test.

export function mark(name: string) {
	if (typeof performance !== 'undefined') performance.mark(name);
}

/** The time from the last version pick to its comparison being shown. */
export function markCompared() {
	if (!performance.getEntriesByName('pick-input').length) return;
	mark('compare-done');
	performance.measure('compare-switch', 'pick-input', 'compare-done');
	performance.clearMarks('pick-input');
}
