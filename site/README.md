# Site

Renders the dataset the collector writes (`static/data/`), as a static
SvelteKit site. Its configuration is in [`vite.config.ts`](vite.config.ts)
(SvelteKit 3 has no `svelte.config.js`).


## Development

The Node version is in [`.prototools`](.prototools) and the Yarn version in
[`package.json`](package.json). [proto](https://moonrepo.dev/proto) reads both;
without it, `corepack enable` gets the right Yarn.

Install the dependencies, then run the site:

```sh
yarn install
yarn dev
```

It reads the dataset in `static/data/`. When there is none, `yarn dev`
first writes an example one: every kind of source, two conformance matrices
with grouped features, and a few release cycles of synthetic history (it needs
cargo). `yarn example` rewrites it. For real data, run the
[collector](../crates/langsframew/README.md) into `static/data/` instead.

- `yarn check`: type-check.
- `yarn lint`: ESLint, with the Svelte and type-aware TypeScript rules
  ([`eslint.config.js`](eslint.config.js)); `yarn lint --fix` applies the
  fixes it can.
- `yarn format`: Prettier, with [`.prettierrc.yaml`](.prettierrc.yaml).
  CI runs the type-check, the linter and `yarn format:check`.
- `yarn up <package>`: update a package. Versions less than a week old are
  refused ([`.yarnrc.yml`](.yarnrc.yml)).
- `yarn build`: the static site, in `build/`. `BASE_PATH=/<repository>`
  serves it under a path, as GitHub Pages does for a project site;
  `yarn preview` reads the same variable.


## Budget tests

Performance budgets (first paint, initial data, switching versions) on a
synthetic dataset ten times today's size:

```sh
cargo run --release -- synthetic --scale 10 --out static/data
yarn build
yarn playwright install chromium
yarn test:budget
```

The same command runs `tests/counts.spec.ts`: a conformance column's chart and
its table header have to count the same features.
