# Repository and history audit (2026-12-07, before v0.2.0-rc.1)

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

## Open decision (history)

The tip is clean. Old blobs still contain the lab host name and workload names, and every commit carries the
maintainer's personal email and, in 15 cases, a co-author trailer. Removing them means rewriting history (new
commit IDs on every branch). That needs the maintainer's approval and is best done before the stack is merged.
