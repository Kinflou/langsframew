// Fetches the dataset (DATA.md): every file at most once, then kept in memory.
import { FORMAT, type ComponentInfo, type Manifest, type Summary } from './dataset.ts';
import { under } from './links.ts';

const files = new Map<string, Promise<unknown>>();

/** Fetch a path relative to the dataset root, once. */
export function fetchData<T>(path: string): Promise<T> {
	let p = files.get(path);
	if (!p) {
		p = fetch(under(`/data/${path}`)).then((r) => {
			if (!r.ok) throw new Error(`${path}: HTTP ${r.status}`);
			return r.json();
		});
		p.catch(() => files.delete(path));
		files.set(path, p);
	}
	return p as Promise<T>;
}

export function loadManifest(): Promise<Manifest> {
	return fetchData<Manifest>('manifest.json').then((m) => {
		if (m.format !== FORMAT) throw new Error(`dataset format ${m.format}, this site reads ${FORMAT}`);
		return m;
	});
}

export function loadSummary(): Promise<Summary> {
	return loadManifest().then((m) => fetchData<Summary>(m.summary));
}

/** A component's keys, per source id. */
export function loadMembers(c: ComponentInfo): Promise<Record<string, string[]>> {
	return fetchData<{ sources: Record<string, string[]> }>(c.members).then((x) => x.sources);
}

/** An error as a page shows it. */
export const errText = (e: unknown) => (e instanceof Error ? e.message : String(e));
