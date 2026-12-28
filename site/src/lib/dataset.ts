// The dataset's files as DATA.md describes them (format 12): types only, and the format itself.

export const FORMAT = 12;

export type Kind = 'bench' | 'fuzz' | 'conformance' | 'size' | 'coverage' | 'compile' | 'ci';

/** The kinds with comparisons, each an area of its own under `/ratio/`. */
export type RatioKind = 'bench' | 'size' | 'compile';
export type Better = 'higher' | 'lower' | null;
export type Value = number | string | boolean | null;
interface SourceInfo {
	id: string;
	kind: Kind;
	title: string;
	repo: string;
	matrix: string | null;
}
export interface Published extends SourceInfo {
	status: 'ok';
	index: string;
}
export interface Unpublished extends SourceInfo {
	status: 'unpublished';
	reason: string;
}
export type ManifestSource = Published | Unpublished;

/** `site` in the sources file (DATA.md). */
export interface Site {
	title: string;
}

/** A declared `project`: what owns a catalog, and what components are part of (DATA.md "Projects"). */
export interface ProjectInfo {
	id: string;
	title: string;
	description: string | null;
	repo: string;
}

/** A declared `matrix`. */
export interface MatrixInfo {
	id: string;
	description: string | null;
	/** The project whose features are its rows. */
	project: string;
}

/** A declared `component`: a binary or library (DATA.md "Components"). */
export interface ComponentInfo {
	id: string;
	title: string;
	type: 'binary' | 'library';
	description: string | null;
	/** The project it is part of. */
	project: string | null;
	/** The sources with any row of it, in the sources file's order. */
	sources: string[];
	/** Its members file: per source, its keys. */
	members: string;
}

/** One side of a comparison: a bench source, what it is called there, and the metric read. */
export interface Side {
	source: string;
	name: string;
	metric: string;
	/** Which of its keys, a pattern whose wildcards stand for the work; null for all of them. */
	keys: string | null;
}

/** A declared `comparison`: benchmarks of the same work or sizes of the same artifacts, each side's over the reference's (DATA.md "Comparisons"). */
export interface Comparison {
	id: string;
	/** Its sources' kind: what is compared. */
	kind: RatioKind;
	title: string;
	/** What to know when reading its ratios. */
	note: string | null;
	/** The reference it is declared with. */
	against: Side;
	sources: Side[];
}

/** A repository's newest report: the commit it measured, and when it was published. */
export interface NewestReport {
	repo: string;
	url: string;
	commit: string;
	published: string;
}

export interface Manifest {
	format: number;
	generated: string;
	/** The GitHub Actions run that wrote it, null elsewhere. */
	run: string | null;
	/** One per repository with reports, the newest first. */
	reports: NewestReport[];
	site: Site;
	/** The declared comparisons, in the sources file's order. */
	comparisons: Comparison[];
	projects: ProjectInfo[];
	matrices: MatrixInfo[];
	sources: ManifestSource[];
	components: ComponentInfo[];
	/** The overview cards' data: one small file (DATA.md "Summary"). */
	summary: string;
}

export interface CardSummary {
	label: string;
	date: string;
	release: string | null;
	spark: (number | null)[];
	sparkLabel: string;
	badge: { text: string; cls: string } | null;
}

/** Every ok source's card, keyed by source id, and per comparison its `sources`' ratios to the reference: null for one with no benchmark in common. */
export interface Summary {
	sources: Record<string, CardSummary>;
	ratios: Record<string, ({ ratio: number; keys: number; better: Better } | null)[]>;
}

export interface Version {
	id: string;
	commit: string;
	date: string;
	cycle: string;
	label: string;
	release: string | null;
	run: string | null;
	toolchain: string | null;
	shard: string;
}

export interface Cycle {
	id: string;
	tag: string | null;
	date: string | null;
	chunk: string;
}

export interface Metric {
	key: string;
	metric: string;
	unit: string | null;
	type: 'number' | 'verdict' | 'state';
	/** What it was built for, when it is reported per target: `metric` ends in `@<target>` then (DATA.md "Targets"). */
	target: string | null;
	group: string | null;
	param: number | null;
	/** Which way is better, null for neither (DATA.md "Which way is better"). */
	better: Better;
}

interface IndexOf<K extends Kind> {
	id: string;
	kind: K;
	title: string;
	repo: string;
	repo_url: string;
	branch: string;
	path: string;
	versions: Version[];
	cycles: Cycle[];
	releases: string;
	metrics: Metric[];
}

export interface BenchIndex extends IndexOf<'bench'> {
	/** The accepted-regressions ledger (DATA.md "Ledgers"). */
	ledger: LedgerEntry[] | null;
	/** The steps file, when its ledger names limits (DATA.md "Steps"). */
	steps: string | null;
}

export interface ConformanceIndex extends IndexOf<'conformance'> {
	matrix: string;
	/** `measured`: the columns measured at another commit than `commit`, and which (DATA.md "conformance"). */
	versions: (Version & { measured: Record<string, string> })[];
	/** The catalog's features; `levels` is the feature's ladder, weakest first. */
	features: Record<string, Feature>;
	/** The catalog's roles, their features expanded (DATA.md "Roles"). */
	roles: Record<string, Role>;
	/** Acknowledged regressions (DATA.md "Ledgers"). */
	ledger: AckEntry[] | null;
	/** The sources its claims' `fuzzed_by` and `benched_by` keys are in (DATA.md "Evidence"). */
	evidence: { fuzz: string | null; bench: string | null };
}

/** Each kind's index. The fields only another kind has are null in the file, and left out here. */
export interface Indexes {
	bench: BenchIndex;
	conformance: ConformanceIndex;
	fuzz: IndexOf<'fuzz'>;
	size: IndexOf<'size'>;
	coverage: IndexOf<'coverage'>;
	compile: IndexOf<'compile'>;
	ci: IndexOf<'ci'>;
}

/** A kind of implementation, and the features it answers for. */
export interface Role {
	title: string;
	description: string | null;
	features: string[];
	/** The ids it had before. */
	replaces: string[] | null;
}

export interface Feature {
	title: string;
	description: string | null;
	requires: string | null;
	levels: string[] | null;
	/** Its levels checked against evidence: by what, and the evidence's greatest age in days. */
	checks: Record<string, { by: string; within: number | null }> | null;
	/** The tests that prove it, ids or globs as the catalog wrote them (DATA.md "Catalogs"). */
	tests: string[] | null;
	/** The project's release that added it, or `unreleased` (DATA.md "Catalogs"). */
	since: string | null;
	/** The ids it had before. */
	replaces: string[] | null;
	/** No longer in the catalog, but claimed at some version (DATA.md "Renames"). */
	retired: boolean;
	/** The feature it is a part of (DATA.md "Composition"). */
	parent: string | null;
	/** A part an implementation may leave out: it doesn't decide its parent's verdict. */
	optional: boolean;
}

/** What a claim may be flagged with (DATA.md "Verdicts"). */
export type Flag = 'contradicted' | 'weakened' | 'premature' | 'out-of-role';

/** Why a claim's level is below the one it reported (DATA.md "Evidence"). */
export interface Lowered {
	from: string;
	level: string;
	why: { key: string | null; reason: string }[];
}

/** One claim in a conformance shard. */
export interface Claim {
	state: string | null;
	/** The checked level; `reported_level` is what the implementation said. */
	level: string | null;
	reported_level: string | null;
	lowered: Lowered | null;
	proven_by: string[] | null;
	failing: string[] | null;
	fuzzed_by: string[] | null;
	benched_by: string[] | null;
	note: string | null;
	tracking: string | null;
	/** Each flag the claim carries, with its ids (DATA.md "Verdicts"). */
	flags: Partial<Record<Flag, string[]>> | null;
	/** The catalog's tests for the feature that the claim didn't run; null when it names none. */
	absent: string[] | null;
}

/** A parent's counted parts in a column: the required ones that apply to the version. */
export interface Parts {
	proven: string[];
	missing: string[];
}

/** Where a key's or a test's file is, at a commit (DATA.md "Locations"); every shard but ci's has them. */
export interface Location {
	path: string;
	/** `[first, last]` lines, 1-based. */
	span: [number, number] | null;
	commit: string;
	/** False when it's the default branch's tip, not the commit that ran. */
	pinned: boolean;
	url: string;
}

export interface AckEntry {
	kind: 'acknowledged';
	subject: string;
	feature: string;
	pr: number | null;
	commit: string | null;
	reason: string | null;
	version: number | null;
}

export interface LedgerEntry {
	kind: 'accepted' | 'removed';
	pr: number;
	bench: string;
	metric: string | null;
	max_percent: number | null;
	renamed_to: string | null;
	reason: string | null;
	version: number | null;
}

/** A bench metric's move beyond its limit (DATA.md "Steps"); `entry` indexes the index's `ledger`. */
export interface Step {
	version: number;
	bench: string;
	metric: string;
	from: number;
	to: number;
	percent: number;
	limit: number;
	status: 'accepted' | 'unexplained' | 'improvement';
	entry: number | null;
}

export interface Chunk {
	versions: number[];
	values: Value[][];
	/** Bench only, when any metric reports one: each value's relative spread (DATA.md). */
	spread?: ((number | null)[] | null)[];
}

/** Where each key's file is (DATA.md "Locations"). */
export type Locations = Record<string, Location>;

/** What every shard but ci's has. */
interface Located {
	locations: Locations;
}

export interface BenchShard extends Located {
	/** Per benchmark, its metrics. */
	benches: Record<string, Record<string, number | null>>;
}

/** A fuzz report, as it was written. */
export interface FuzzShard extends Located {
	targets?: Record<string, FuzzTarget>;
	proptest?: { cases?: number; properties?: Record<string, string>; error?: string } | null;
}

export interface FuzzTarget {
	seconds?: number | null;
	executions?: number | null;
	corpus?: number | null;
	findings?: number | null;
	error?: string;
}

/** An artifact's own sizes, when it has them, and each target's. */
export interface SizeShard extends Located {
	artifacts: Record<string, Partial<Sizes> & { targets?: Record<string, Sizes> }>;
}

export interface Sizes {
	bytes: number | null;
	gzip_bytes: number | null;
}

/** A compile report, as it was written. */
export interface CompileShard extends Located {
	units: Record<string, { seconds?: number | null }>;
	total_seconds?: number | null;
	runner?: string | null;
	profile?: string | null;
}

export interface CoverageShard extends Located {
	totals: Coverage;
	units: Record<string, Coverage>;
}

/** Those the tool counted. */
export type Coverage = Partial<Record<'lines' | 'functions' | 'branches', Counts>>;

export interface Counts {
	covered: number | null;
	total: number | null;
}

/** A workflow run. */
export interface CiShard {
	workflow: string;
	event: string | null;
	conclusion: string | null;
	run_attempt: number | null;
	duration_s: number | null;
	html_url: string | null;
}

export interface ConformanceShard extends Located {
	subjects: Record<string, Record<string, Claim>>;
	/** The version of the project each subject was checked against, when it says (DATA.md "Catalog versions"). */
	against: Record<string, string>;
	/** The role each subject fills, when it names one (DATA.md "Roles"). */
	roles: Record<string, string>;
	/** The evidence source's version the checks read. */
	evidence: { fuzz: string | null };
	/** Per subject and parent, its counted parts: those `proven` and those not (DATA.md "Composition"). */
	parts?: Record<string, Record<string, Parts>>;
}

/** Each kind's shard: one version's whole report. */
export interface Shards {
	bench: BenchShard;
	conformance: ConformanceShard;
	fuzz: FuzzShard;
	size: SizeShard;
	coverage: CoverageShard;
	compile: CompileShard;
	ci: CiShard;
}
