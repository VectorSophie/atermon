# Repository and history audit (2026-12-07, v0.2.0-rc.1)

Scope: every object reachable from any ref (22 refs, 58 commits, 1,638 objects), all commit messages, the
eight pull-request descriptions, and the members of the one archive in history
(`research/results/r4/e9/transcripts.tar.gz`, 424 files), plus the files at the release tip. Scripts: pattern
scans over `git cat-file --batch` (values that looked like credentials would have been reported by length and
location only).

## Results

| check | history | tip |
|---|---|---|
| Credentials: API keys (OpenAI/Anthropic, GitHub, AWS, Hugging Face, Slack), private keys, bearer values, assigned secrets, 48-hex local tokens | none | none |
| The lab's model-server API key (compared by value, never printed) | absent from contents, archive and messages | absent |
| Email addresses in content | only `mail@acme.invalid` (test fixture) | same |
| Home directories, Windows user paths, tailnet or private IP addresses | none (`/home/host` placeholder in transcripts) | none |
| Lab host name | 6 files | **removed** (now "the lab host") |
| Names of other workloads on the lab host (model servers, unrelated projects) | 11 files | **removed** (neutral descriptions); our own containers (`atermon-vllm`) stay, as experiment scripts need them |
| Commit author and committer | all 58 commits: the maintainer's GitHub name and personal email address | unchanged (metadata) |
| Promotional trailers | 15 commits carry `Co-Authored-By: Claude …` | not in new commits |
| PR descriptions | #1–#5 ended with a "Generated with" line | removed from the descriptions |

Tailscale appears as a documented product feature (serving over a tailnet), not as infrastructure.

## Redistribution

- Vendored: xterm.js 6.0.0 (MIT, licence and tarball hash in `crates/atermon/web/vendor/`). Release archives
  carry `THIRD_PARTY_LICENSES` generated from the Rust dependency tree (`about.toml`) and
  `dev/licenses/NON_RUST_COMPONENTS.txt`.
- No code from the repositories without a licence or with an unclear one (read-only per
  `research/notes/licensing.md`); the only textual match is a coincidental substring in minified xterm.js.
- Research results contain screen captures and transcripts of third-party programs (nethack's banner, Claude
  Code's interface, model outputs from open-weight models run locally): short, factual evaluation records.
- Licence headers: every shipped source file now carries an SPDX identifier (runtime AGPL-3.0-only; protocol
  crate, spec, SDKs, profiles Apache-2.0), matching the crate manifests.

## History rewrite (done, with the maintainer's approval)

- Before the stack was merged, every branch was rewritten (`git filter-branch`). The lab host name and the
  names of other workloads were replaced in all historical blobs. Co-author trailers and "Generated with"
  lines were removed from every commit message.
- Kept by the maintainer's choice: author and committer names, the personal email address, timestamps,
  messages and commit structure.
- Verified per branch: the same commit count, topology, identities and dates. Messages differ only in the
  removed lines, and contents differ only in the substitutions. No infrastructure names or trailers remain.
- A full backup bundle of the pre-rewrite refs is kept privately, outside the repository.
- GitHub may keep the old commits reachable through cached pull-request refs until it garbage-collects them.
