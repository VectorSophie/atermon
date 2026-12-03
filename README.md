<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/svg/stacked-dark.svg">
  <img alt="Atermon" src="assets/brand/svg/stacked-light.svg" width="300">
</picture>

# Atermon

*ἀτέρμων · Without boundaries.*

Any terminal. Any client. Anywhere.

Atermon is a planned open runtime and protocol for making existing interactive terminal applications accessible to humans, agents, and other software without modifying the applications themselves.

**Status:** pre-development. This repository currently contains branding and initial design notes. No runtime or protocol implementation exists yet.

## Intended experience

```sh
# Proposed commands, not yet implemented
atermon expose -- vim notes.txt
atermon attach notes
```

Local-first, protocol-first, application-agnostic. The intended foundation is a PTY-backed session runtime with structured terminal state, input, reconnection and transferable control. Browser clients, SDKs, and remote transports can build on that foundation.

## Branding

See `assets/brand/README.md` for SVG masters, transparent PNG exports, app icons, social previews and color variants.

## License

GNU Affero General Public License v3.0 only (`AGPL-3.0-only`). See `LICENSE`.
