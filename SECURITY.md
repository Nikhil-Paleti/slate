# Security

Please report security problems privately, through
[GitHub's private reporting](https://github.com/Nikhil-Paleti/slate/security/advisories/new),
not in a public issue. Say what you found and how to reproduce it.

## What slate trusts

slate has no login of its own. It trusts a login proxy in front of it
(Caddy with forward auth, for example) to say who is calling, in a header.
Every request must also carry a shared secret that only the proxy knows,
so nothing but the proxy can reach slate. slate refuses to start without
that secret and an owner name.

So a sound setup needs:

- slate listening on loopback only, behind the proxy.
- The proxy stripping any identity headers the client sends.
- The secret readable only by root and the proxy.

Reports about a missing or misconfigured proxy are welcome as
documentation fixes.
