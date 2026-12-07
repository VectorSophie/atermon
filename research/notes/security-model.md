# Security model

**Premise:** a hosted PTY runs code with the **full privileges of the user who started it**. Atermon is a remote-control surface for that user's account. It is **not a sandbox**, and isolation is out of scope (see non-goals). Everything below is about *who can reach the controls*, and what they can see or do.

## Assets

1. **Control:** the ability to write to the PTY, which is equivalent to running code as the user.
2. **Observation:** screen contents, scrollback and the raw log. These contain secrets, such as tokens printed by CLIs, `.env` contents and password prompts.
3. **Session metadata:** process names, cwd (OSC 7), titles.
4. **Terminal-originated actions:**
   - OSC 52 clipboard writes;
   - OSC 8 links;
   - file-transfer-like escapes;
   - query answers that leak client information if forwarded.

## Threat actors and channels

| actor | channel | mitigation (v1) |
|---|---|---|
| another local user | Unix socket | socket in `$XDG_RUNTIME_DIR/atermon/` (0700 directory, 0600 socket); verify `SO_PEERCRED` uid == owner; no abstract sockets |
| same user, other process | Unix socket | **Same trust domain by definition** (it could ptrace you anyway). Document it, don't pretend otherwise. |
| network attacker | WebSocket / HTTP | off by default; binds 127.0.0.1 only unless explicitly configured; non-loopback requires TLS **and** an auth token; strict Origin check; no auth in the URL query (it ends up in logs) |
| malicious web page in the user's browser | WS to localhost, DNS rebinding | Origin allow-list + Host header check + a per-session bearer token not reachable by the page (the lesson from Jupyter and other localhost dev servers) |
| remote collaborator | SSH / relay | identities pinned by the host (Upterm-style authorized_keys or GitHub/GitLab users); **read-only by default** (ttyd's `-W` lesson); write requires a lease grant |
| AI agent client | any | an agent is a client like any other: it holds a lease or it doesn't. **Prompt injection from screen content** is the agent's problem, but Atermon must not make it worse: never auto-execute anything derived from screen text; mark untrusted regions (output vs prompt via OSC 133) |
| the hosted app itself | escape sequences | treat app output as untrusted. Don't forward OSC 52 writes to clients without per-client opt-in. Answer queries **from the host emulator, never from clients** (so client details don't leak and clients can't inject input). Cap title/OSC string lengths. |
| a recording reader | log files | logs are as sensitive as the session: 0600, opt-in, **redact while echo is off** (secret prompt detected: ICANON on, ECHO off) |

## Authorisation model

- **Roles per client:** `observer` (read state), `controller` (input), `owner` (lease management, resize, signal, kill). These are the same concepts as uterm's viewer/operator/admin, and are prior art.
- **Lease:**
  - At most one controller at a time.
  - A lease is explicitly granted, expires, and can be revoked by the owner. Transfer is observable by all clients.
  - Inputs carry `lease_id` and `expect_revision`.
  - **No "everybody types at once" mode by default** (terminal-use and ttyd do this). It can be an explicit owner setting.
- **Signals and resize** are owner-or-controller only. Every client sees resizes.

## Hard rules (inherited from the brief)

- No unauthenticated remote terminal, ever. Loopback-only is the default. Remote access requires TLS (or SSH) plus authentication.
- No claim that a PTY is a sandbox. Users who need isolation run Atermon **inside** a container or VM (as the R0 lab did).
- No LLM in the core. Classification of content (secrets, prompts) is deterministic: termios state, OSC 133, regexes the user configures.

## Open questions for R1

- Token distribution for the browser client: a one-time URL with a fragment token exchanged for an HttpOnly cookie (Jupyter's pattern) vs requiring a reverse proxy.
- Should observers see input echo during secret prompts? Proposal: blank the cells while echo is off. The emulator never sees typed secrets anyway when echo is off; only the raw input log does.
- Audit log format: who held the lease, when, and the inputs (redacted).
- Windows: named-pipe ACLs; ConPTY offers no foreground-process or termios signals for the secret-prompt heuristic.
