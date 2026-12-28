# Protecting the `reports` branch

The history of a producer's `reports` branch is its data: each commit that
changed a report is one version on the site, and the collector reads them all
from there. If the branch is deleted or rewritten, those versions are lost.

It isn't the default branch, so rules made for that one don't cover it. Give
it a ruleset of its own, in every repository that publishes.


## The ruleset

```json
{
  "name": "reports branch",
  "target": "branch",
  "enforcement": "active",
  "bypass_actors": [],
  "conditions": {
    "ref_name": { "include": ["refs/heads/reports"], "exclude": [] }
  },
  "rules": [
    { "type": "deletion" },
    { "type": "non_fast_forward" },
    { "type": "required_linear_history" }
  ]
}
```

Save it as `reports-branch.json`, and create it as an admin of the repository:

```sh
gh api -X POST repos/<owner>/<repository>/rulesets --input reports-branch.json
```

- **`deletion`** and **`non_fast_forward`** keep the published versions: nobody
  can delete the branch or force-push it.
- **`required_linear_history`** refuses merge commits. The collector follows
  first parents only, so it would miss the versions a merge brought in.
- **`bypass_actors` is empty**, so the rules hold for admins too. An admin's
  own mistake, or a script running with their token, is the likeliest way to
  lose the branch.

The ruleset can be there before the branch is: the first publish still creates
it.

On GitHub's Free plan, rulesets work in public repositories only. An
organization on the Team or Enterprise plan can have one ruleset for all its
repositories, instead of one in each.


## Rules that stop publishing

`publish-report` pushes its commit straight to the branch, so leave these out:

- **Require a pull request**, or **status checks**: there is no pull request.
- **Require signed commits**: its commits aren't signed.
- **Restrict creations**: the first publish creates the branch.


## Who can write to it

The ruleset protects what is published, not who publishes. Anyone with write
access can still add a commit, and so can any job with `contents: write`. To
say on the branch itself that it is CI's, give `publish-report` a `readme`,
which it publishes as the branch's `README.md`.

Where that isn't enough, GitHub's **Restrict updates** rule lets only the
ruleset's bypass list push. Publishing then needs a credential on that list,
such as a deploy key.


## Correcting a report

- **A wrong report:** publish a corrected one. It may measure the same commit,
  and becomes the newest version; the wrong one stays in the history.
- **Something that must be erased**, such as a leaked secret: set the ruleset's
  enforcement to disabled, rewrite the branch, and enable it again. Revoke the
  secret too, as others may have fetched it.
