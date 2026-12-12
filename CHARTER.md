# Lattice charter

Draft for discussion · [Architecture](docs/architecture/README.md)

## Give each decision one owner

An import and a manual correction must agree on what identifies a track. Both use the same matching rules. A contributor changing those rules should be able to find one owner and demonstrate the effect through both paths.

## Use words that describe what we know

Use the [glossary](docs/product/GLOSSARY.md) across commands, code and documentation. If an agent adds a planned set, the DJ's play count must stay unchanged.

## Explain every connection

Keep the source and the uncertainty behind each claim. When a DJ corrects a remix, they should be able to see which connections changed and why.

## Make preferences inspectable

A DJ can favor familiar transitions for a performance and unfamiliar ones for practice. The same evidence should support both requests. A change in preference must never rewrite history.

## Keep the DJ in control

A DJ and an agent should be able to inspect and correct the same data. Repeating an import must be safe. Closing Lattice during a set should leave Serato playing and the music library untouched.

## Enforce what matters

Use types and lint rules for boundaries, runtime checks for external data, and reproducible scenarios for behavior. Every check should name the failure it prevents and tell a contributor where to fix it.
